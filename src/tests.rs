use crate::{
    bundle::fingerprint,
    invent::{controls, invent},
    local::{Files, safe_name, write_new},
    privacy::{Guard, formula, normalize},
    recipe::{Recipe, filenames},
    reduce::ddmin,
    runner::{Limits, Verdict, classify},
    table::{self, Table},
};
use std::{collections::HashSet, fs};

fn parse(bytes: &[u8]) -> Table {
    Table::parse(bytes, b',', &mut usize::MAX.clone()).unwrap()
}

fn guard_for(data: &[Table]) -> Guard {
    let mut r = Recipe::load(None).unwrap();
    r.keep.clear();
    r.script = "".to_owned();
    r.expected = "Working".into();
    r.actual = "Broken".into();
    r.failure = "matched".into();
    Guard::new(data, &r).unwrap()
}

fn next(state: &mut u64) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state as usize
}

#[test]
fn only_exact_successful_lines_are_accepted() {
    use Verdict::*;
    for (ok, stdout, verdict) in [
        (true, "FAIL match", Fail),
        (true, "FAIL match\r\n", Fail),
        (true, "FAIL match\n", Fail),
        (true, "FAIL match x", Other),
        (true, "FAIL different", Other),
        (true, "FAIL match\nPASS", Other),
        (false, "FAIL match", Error),
        (false, "PASS", Error),
        (false, "", Error),
        (true, "PASS", Pass),
        (true, "INVALID", Invalid),
        (true, " PASS", Error),
        (true, "PASS\n\n", Error),
        (true, "PASS\r", Error),
    ] {
        assert_eq!(classify(ok, stdout.as_bytes(), "FAIL match"), verdict);
    }
    assert_eq!(classify(true, b"\xff", "FAIL match"), Error);
}

#[test]
fn launcher_and_replay_share_python_flags() {
    let mut r = Recipe::load(None).unwrap();
    r.runtime = "py".into();
    assert_eq!(
        r.arguments(&filenames("failing", 1)),
        ["-I", "-B", "check.py", "failing.csv"]
    );
    assert_eq!(
        r.replay_command(&filenames("failing", 1), ""),
        "py -3 -I -B check.py failing.csv"
    );
}

#[test]
fn limits_cannot_disable_verification() {
    for (s, r, n) in [
        (0.0, 2, 1),
        (f64::NAN, 2, 1),
        (3600.01, 2, 1),
        (1., 1, 10),
        (1., 101, 1),
        (1., 2, 0),
    ] {
        assert!(Limits::new(s, r, n).is_err());
    }
}

#[test]
fn example_injects_a_single_collision() {
    let t = parse(&table::example(20000));
    assert_eq!(t.rows.len(), 20000);
    let distinct: HashSet<_> = t.rows.iter().map(|r| r[0].trim()).collect();
    assert_eq!(distinct.len(), 19999);
}

#[test]
fn parse_errors_never_echo_cells() {
    for (raw, code) in [
        (&b"\xff"[..], "encoding"),
        (b"", "header"),
        (b"\n", "header"),
        (b"a\n\"private", "csv"),
        (b"a\n\"private\"x", "csv"),
        (b"a,b\nprivate\n", "row_width"),
        (b"a\n\n", "row_width"),
        (b"a\npr\"ivate", "csv"),
    ] {
        let e = Table::parse(raw, b',', &mut 100).unwrap_err();
        assert_eq!(e.code, code);
        assert!(!e.message.contains("private"));
    }
    assert_eq!(
        Table::parse(b"x,y\n1,2", b',', &mut 3).unwrap_err().code,
        "cells"
    );
    let huge = format!("name\n{}", "a".repeat(131_073));
    assert_eq!(
        Table::parse(huge.as_bytes(), b',', &mut 100)
            .unwrap_err()
            .code,
        "csv"
    );
}

#[test]
fn embedded_bom_and_multiline_heading_survive_projection() {
    let t = parse("id,\u{feff}key,\"a\r\nb\"\r1,2,3\r".as_bytes());
    let selected = t.select(&[1, 2], true);
    assert_eq!(parse(&selected.encode()), selected);
    assert_eq!(selected.header[0], "\u{feff}key");
}

#[test]
fn randomized_csv_roundtrips_and_controls() {
    let chars: Vec<_> = "ab XY19ßéあ\t\r\n\0\"',;|+()[]🍋".chars().collect();
    let mut seed = 551993;
    for i in 0..1000 {
        let sep = b",;|\t"[i % 4];
        let nl = ["\r\n", "\n", "\r"][(i / 4) % 3];
        let mut data = if i % 24 < 12 {
            String::from("\u{feff}")
        } else {
            String::new()
        };
        data.push_str(&format!("field_1{}field_2", sep as char));
        for _ in 0..=next(&mut seed) % 5 {
            data.push_str(nl);
            for field in 0..2 {
                if field == 1 {
                    data.push(sep as char);
                }
                data.push('"');
                for _ in 0..next(&mut seed) % 13 {
                    let c = chars[next(&mut seed) % chars.len()];
                    data.push(c);
                    if c == '"' {
                        data.push('"');
                    }
                }
                data.push('"');
            }
        }
        if i % 48 < 24 {
            data.push_str(nl);
        }
        let t = Table::parse(data.as_bytes(), sep, &mut 100).unwrap();
        assert_eq!(Table::parse(&t.encode(), sep, &mut 100).unwrap(), t);
        let input = [t];
        let guard = guard_for(&input);
        let fake = (0..9)
            .find_map(|trial| invent(&input, &guard, trial))
            .expect("synthetic mapping");
        assert!(guard.safe(&fake));
        assert_eq!(
            Table::parse(&fake[0].encode(), sep, &mut 100).unwrap(),
            fake[0]
        );
        for (a, b) in input[0]
            .rows
            .iter()
            .flatten()
            .zip(fake[0].rows.iter().flatten())
        {
            assert_eq!(a.is_empty(), b.is_empty());
            assert!(a.is_empty() || a != b);
        }
        let mut changed = false;
        for edit in controls(&fake, &guard) {
            let mut fixed = fake.clone();
            edit.apply(&mut fixed);
            assert!(guard.safe(&fixed));
            assert_ne!(edit.old, edit.new);
            assert_eq!(
                Table::parse(&fixed[0].encode(), sep, &mut 100).unwrap(),
                fixed[0]
            );
            changed = true;
        }
        assert!(changed);
    }
}

#[test]
fn all_required_index_sets_are_recovered() {
    for n in 0..=9 {
        for mask in 0..(1 << n) {
            let needed: Vec<_> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
            let got = ddmin(n, false, |kept| Ok(needed.iter().all(|i| kept.contains(i)))).unwrap();
            assert_eq!(got, needed);
        }
    }
}

#[test]
fn non_monotone_predicates_end_at_a_local_minimum() {
    let mut seed = 89023;
    for _ in 0..1000 {
        let outcomes = next(&mut seed) as u64 | 1 << 63;
        let valid = |s: &[usize]| {
            let bits = s.iter().fold(0u32, |mask, &i| mask | (1 << i));
            outcomes & (1u64 << bits) != 0
        };
        let kept = ddmin(6, false, |s| Ok(valid(s))).unwrap();
        assert!(valid(&kept));
        for i in 0..kept.len() {
            let mut candidate = kept.clone();
            candidate.remove(i);
            assert!(!valid(&candidate));
        }
    }
}

#[test]
fn reduction_retains_a_heading() {
    assert_eq!(ddmin(5, true, |_| Ok(true)).unwrap().len(), 1);
    assert!(ddmin(1, false, |_| Ok(true)).unwrap().is_empty());
}

#[test]
fn linked_values_blanks_dates_and_spaces() {
    let input = [
        parse(b"key,birth,code\nOrchard,1998-01-03,\nOrchard ,1992-03-17,00319\n"),
        parse(b"ref,stamp\nOrchard,1998-01-03\n"),
    ];
    let guard = guard_for(&input);
    let fake = invent(&input, &guard, 0).unwrap();
    let a = &fake[0].rows;
    assert_eq!(a[0][0..2], fake[1].rows[0]);
    assert_eq!(format!("{} ", a[0][0]), a[1][0]);
    assert!(a[0][1] > a[1][1]);
    assert!(a[0][2].is_empty());
    assert!(a[1][2].starts_with("00"));
}

#[test]
fn leading_zeros_and_case_do_not_collapse() {
    let input = [parse(b"key\n00342\n342\nMARBLE\nMarble\nmarble\n")];
    let fake = invent(&input, &guard_for(&input), 0).unwrap();
    let a = &fake[0].rows;
    assert_eq!(a[0][0].parse::<usize>(), a[1][0].parse::<usize>());
    assert_eq!(a.iter().collect::<HashSet<_>>().len(), 5);
    assert_eq!(normalize(&a[2][0]), normalize(&a[3][0]));
    assert_eq!(normalize(&a[2][0]), a[4][0]);
}

#[test]
fn long_digit_components_preserve_width_and_significance() {
    for width in [65_536, 130_000] {
        let csv = format!(
            "ref\npart|{}\n{}123\n123\n7\n",
            "9".repeat(width),
            "0".repeat(width - 3)
        );
        let input = [parse(csv.as_bytes())];
        let fake = invent(&input, &guard_for(&input), 0).unwrap();
        let rows = &fake[0].rows;
        assert_eq!(rows[0][0], format!("x17|{}17", "0".repeat(width - 2)));
        assert_eq!(rows[1][0], format!("{}718", "0".repeat(width - 3)));
        assert_eq!(rows[2][0], "718");
        assert_eq!(rows[3][0], "9");
    }
}

#[test]
fn no_collisions_with_removed_fields_or_controls() {
    let input = [parse(b"ref\nDEMO-17\nDeMo-18 \nCanary773\nCanary773 \n")];
    let guard = guard_for(&input);
    let reduced = [input[0].select(&[2, 3], false)];
    let fake = invent(&reduced, &guard, 0).unwrap();
    assert!(guard.safe(&fake));
    for edit in controls(&fake, &guard) {
        assert!(guard.clear(&edit.new));
    }
}

#[test]
fn formula_and_compatibility_characters() {
    assert_eq!(normalize(" Straße "), normalize("STRASSE"));
    for value in ["=SUM(1,2)", " +cmd", "@read", "-formula", "＝SUM(2)"] {
        assert!(formula(value));
        let mut r = Recipe::load(None).unwrap();
        r.keep = [value.to_owned()].into();
        assert!(Guard::new(&[parse(b"key\n1")], &r).is_err());
    }
    assert!(!formula("-0012.34"));
}

#[test]
fn structural_values_are_safe() {
    let input = [parse(
        b"ref,contact,calendar,amount\n \t,user@example.org,2032-01-01,-012.90\n\
          hidden\0leaf,other@example.net,2000-01-09,0.00\n",
    )];
    let guard = guard_for(&input);
    let fake = invent(&input, &guard, 0).unwrap();
    assert!(guard.safe(&fake));
    assert!(fake[0].rows[0][1].ends_with("@example.invalid"));
    assert!(fake[0].rows[1][0].contains('\0'));
    assert!(fake[0].rows[0][2] > fake[0].rows[1][2]);
}

#[test]
fn duplicate_heading_control_changes_one_heading() {
    let input = [parse(b"secret-h,secret-h\nleft,right\n")];
    let guard = guard_for(&input);
    let mut fake = invent(&input, &guard, 0).unwrap();
    let edit = controls(&fake, &guard).next().unwrap();
    assert_eq!(edit.row, -1);
    edit.apply(&mut fake);
    assert_ne!(fake[0].header[0], fake[0].header[1]);
}

#[test]
fn hidden_heading_does_not_conflict_with_dunder_name() {
    let data = [parse(b"customer_id,name\nabc,Bob\nabc ,Sam\n")];
    let mut r = Recipe::load(None).unwrap();
    assert!(!Guard::new(&data, &r).unwrap().clear("name"));
    r.script.push_str("\nprint('name')");
    assert!(Guard::new(&data, &r).is_err());
}

#[test]
fn disclosure_guard_covers_dropped_columns_and_comments() {
    let input = [parse(
        b"customer_id,internal_reference\nABC-4567,Narrowgate\nzx,client183",
    )];
    for secret in [
        "# abc-4567",
        "# User ZX",
        "const user = 'zx'",
        "# person@example.org",
        "# /home/person/log",
        r"# C:\Users\account",
        "# password=dummy-value",
        r#"# "api_key": "dummy-value""#,
        "# Authorization: Bearer dummy-token",
        "# secret='access'",
        r"x=b'client\x31\x38\x33'",
        "# \u{202d}",
        "# internal_reference",
        "# ＮＡＲＲＯＷＧＡＴＥ",
        "# -----BEGIN PRIVATE KEY-----",
    ] {
        let mut r = Recipe::load(None).unwrap();
        r.script = secret.to_string();
        assert!(Guard::new(&input, &r).is_err(), "{secret}");
    }
    let mut r = Recipe::load(None).unwrap();
    r.actual = "Narrowgate returned".into();
    assert!(Guard::new(&input, &r).is_err());
    let g = guard_for(&input);
    assert!(
        g.check_output(
            &Files::from([("file".into(), b"xCLIENT183y".to_vec())]),
            &[],
            &[input[0].encode()],
            b','
        )
        .is_err()
    );
}

#[test]
fn drive_paths_are_distinct_from_urls_and_labels() {
    let data = [parse(b"customer_id\nCanary773\n")];
    let mut recipe = Recipe::load(None).unwrap();
    for source in [
        r"# https://example.org/help",
        r"print('Result:\n')",
        r"print('Output:\t')",
    ] {
        recipe.script = source.into();
        assert!(Guard::new(&data, &recipe).is_ok(), "{source}");
    }
    for source in [
        r"C:\Users\sample",
        r"open('d:/work/sample')",
        r"print('first\nC:\\Users\\sample')",
        r"print('first\td:/work/sample')",
        r"# https://example.org/home/sample",
    ] {
        recipe.script = source.into();
        let error = Guard::new(&data, &recipe).err().unwrap();
        assert_eq!(error.code, "disclosure", "{source}");
    }
}

#[test]
fn escaped_nul_is_printable_but_decoded_secrets_still_block() {
    let data = [parse(b"customer_id\nCanary773\n")];
    let mut recipe = Recipe::load(None).unwrap();
    recipe.script = r"field.partition('\x00')".into();
    assert!(Guard::new(&data, &recipe).is_ok());
    for script in [
        "field.partition('\0')",
        r"print('Can\x61ry773')",
        r"open('\x2fhome/user')",
    ] {
        recipe.script = script.into();
        assert!(Guard::new(&data, &recipe).is_err());
    }
}

#[test]
fn approved_heading_can_still_be_private_data() {
    assert!(
        Guard::new(
            &[parse(b"customer_id\ncustomer_id\n")],
            &Recipe::load(None).unwrap()
        )
        .is_err()
    );
}

#[test]
fn public_declarations_do_not_relax_replacement() {
    let data = [parse(b"customer_id,value\ncustomer_id,demo-17\n")];
    let mut recipe = Recipe::load(None).unwrap();
    recipe.public_words = ["customer_id", "value", "demo-17"]
        .map(str::to_owned)
        .into();
    let guard = Guard::new(&data, &recipe).unwrap();
    let fake = invent(&data, &guard, 0).unwrap();
    assert_eq!(fake[0].header[0], "customer_id");
    assert_ne!(fake[0].header[1], "value");
    assert!(fake[0].rows[0].iter().all(|s| guard.clear(s)));
}

#[test]
fn paths_are_flat_and_portable() {
    for bad in [
        "../escape",
        "a/b",
        r"a\b",
        "NUL",
        "con.txt",
        "file:stream",
        "..",
        "file.",
        "COM1.py",
        "lpt9",
    ] {
        assert!(!safe_name(bad), "{bad}");
    }
    assert_eq!(filenames("test", 3), ["test.csv", "test2.csv", "test3.csv"]);
}

#[test]
fn write_never_overwrites_or_escapes() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("dest");
    let files = Files::from([("a".into(), vec![1])]);
    assert!(write_new(&path, &Files::from([("../escape".into(), vec![])])).is_err());
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
    write_new(&path, &files).unwrap();
    assert!(write_new(&path, &Files::new()).is_err());
    assert_eq!(fs::read(path.join("a")).unwrap(), [1]);
}

#[test]
fn review_hash_covers_names_lengths_and_bytes() {
    let hashes = [("x", "yz"), ("xy", "z"), ("xy", "Z")]
        .map(|(n, b)| fingerprint(&Files::from([(n.into(), b.as_bytes().to_vec())])));
    assert_eq!(HashSet::from(hashes).len(), 3);
}

#[cfg(unix)]
#[test]
fn workdir_and_export_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = crate::local::workdir().unwrap();
    let out = tmp.path().join("bundle");
    write_new(&out, &Files::from([("check.py".into(), b"pass".to_vec())])).unwrap();
    for p in [tmp.path(), &out] {
        assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o077, 0);
    }
}

#[test]
fn rejects_raw_and_quoted_oversize_at_the_field_limit() {
    for quoted in [true, false] {
        for count in [131_072, 131_073] {
            let body = "X".repeat(count);
            let raw = if quoted {
                format!("key\n\"{body}\"\n")
            } else {
                format!("key\n{body}\n")
            };
            assert_eq!(
                Table::parse(raw.as_bytes(), b',', &mut 8).is_ok(),
                count == 131_072
            );
        }
    }
}

#[test]
fn projection_matches_selected_encoding() {
    let t = parse("\u{feff}a,\u{feff}key,c\r\nλ,\"x\"\"z\",\r\nz,\"x\ny\",3".as_bytes());
    for rows in [&[][..], &[1], &[0, 1]] {
        for columns in [&[0][..], &[1], &[1, 2], &[2], &[2, 0, 1]] {
            let expected = t.select(rows, false).select(columns, true);
            let encoded = t.project(Some(rows), Some(columns));
            assert_eq!(expected.encode(), encoded);
            assert_eq!(parse(&encoded).rows, expected.rows);
        }
    }
}

#[test]
fn synthetics_keep_calendar_order_over_leap_day() {
    let t = parse(b"day\n2000-02-29\n2000-02-28\n2000-03-01\n2000-02-29\n2001-01-01\n");
    let input = [t];
    let fake = invent(&input, &guard_for(&input), 0).unwrap();
    let rows = &fake[0].rows;
    assert_eq!(rows[0][0], rows[3][0]);
    assert_eq!(rows[1][0], "2001-01-02");
    assert!(rows[1] < rows[0] && rows[0] < rows[2] && rows[2] < rows[4]);
}

#[test]
fn most_date_attempts_use_past_years_but_some_try_the_future() {
    let input = [parse(b"day\n2019-04-01\n2001-01-01\n2032-01-01\n")];
    let guard = guard_for(&input);
    let mut past = 0;
    let mut future = 0;
    for attempt in 0..9 {
        let fake = invent(&input, &guard, attempt).unwrap();
        let rows = &fake[0].rows;
        assert!(rows[1] < rows[0] && rows[0] < rows[2]);
        assert!(rows.iter().all(|row| !input[0].rows.contains(row)));
        if rows[2][0].as_str() < "2020-01-01" {
            past += 1;
        }
        if rows[1][0].as_str() > "2030-01-01" {
            future += 1;
        }
    }
    assert!(past > 4 && future > 0, "{past} past, {future} future");
}

#[test]
fn arbitrary_bytes_fail_cleanly_or_round_trip() {
    let mut seed = 488112;
    for _ in 0..5000 {
        let len = 1 + next(&mut seed) % 80;
        let raw: Vec<_> = (0..len)
            .map(|_| match next(&mut seed) % 10 {
                0 => b'\r',
                1 => b'\n',
                2 => b'"',
                3 => b',',
                4 => next(&mut seed) as u8,
                _ => b'a' + (next(&mut seed) % 26) as u8,
            })
            .collect();
        if let Ok(t) = Table::parse(&raw, b',', &mut 128) {
            let out = parse(&t.encode());
            assert_eq!(out.header, t.header);
            assert_eq!(out.rows, t.rows);
        }
    }
}

#[test]
fn indexed_screening_still_finds_normalized_values() {
    let mut csv = String::from("field\nStraße42\n");
    for i in 0..1100 {
        csv.push_str(&format!("synthetic{i}\n"));
    }
    let guard = guard_for(&[parse(csv.as_bytes())]);
    for (text, safe) in [("beforeSTRASSE42after", false), ("stranger", true)] {
        let files = Files::from([("file".into(), text.as_bytes().to_vec())]);
        assert_eq!(
            guard
                .check_output(&files, &[], &[csv.as_bytes().to_vec()], b',')
                .is_ok(),
            safe
        );
    }
}

#[test]
fn credential_prefixes_start_at_word_boundaries() {
    let input = [parse(b"column\nvalue123\n")];
    let mut recipe = Recipe::load(None).unwrap();
    recipe.keep.clear();
    recipe.script.clear();
    for id in [
        "task-merge-duplicates",
        "disk-usage-mismatch",
        "risk-score-rounding",
        "debugghp_abcdefghijkl",
    ] {
        recipe.failure = id.into();
        assert!(Guard::new(&input, &recipe).is_ok(), "{id}");
    }

    recipe.failure = "matched".into();
    // Assemble synthetic credentials so history scans don't flag the fixtures.
    for (prefix, suffix) in [
        ("sk-", "abcdefghijkl"),
        ("ghp_", "abcdefghijkl"),
        ("github_pat_", "abcdefghijkl"),
        ("AKIA", "0123456789ABCDEF"),
        ("ASIA", "0123456789ABCDEF"),
        ("sk_live_", "abcdefghijkl"),
        ("sk_test_", "abcdefghijkl"),
        ("xoxb-", "123456-abcdef"),
        ("xoxp-", "123456-abcdef"),
        ("AIza", "01234567890123456789012345678901234"),
        ("eyJ", "hbGciOiJIUzI1NiJ9.e30.fake_signature"),
    ] {
        recipe.script = format!("example = '{prefix}{suffix}'");
        let err = Guard::new(&input, &recipe).err().expect("credential");
        assert_eq!(err.code, "disclosure", "{prefix}");
    }
}
