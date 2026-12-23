use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output, Stdio},
    time::Instant,
};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_fake-repro");
const SAMPLE: &str = include_str!("../starter/repro.toml");
const CHECK: &str = include_str!("../starter/check.py");
const PRIVATE: &str = "record_key\nCanary773\n";

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(dir)
        .env("FR_PRIVATE", "do not copy")
        .env("TZ", dir.join("flip"))
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn response(dir: &Path, args: &[&str], status: i32) -> Value {
    let out = run(dir, args);
    assert!(out.stderr.is_empty(), "unexpected stderr");
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(status), "code {:?}", value["code"]);
    if status != 0 {
        assert_eq!(value["status"], "blocked");
        assert!(value.get("files").is_none());
        assert!(!String::from_utf8_lossy(&out.stdout).contains("Canary"));
    }
    value
}

fn project(source: &str, data: &str) -> TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("check.py"), source).unwrap();
    fs::write(
        root.path().join("repro.toml"),
        SAMPLE.replace("[\"customer_id\"]", "[]"),
    )
    .unwrap();
    fs::write(root.path().join("private.csv"), data).unwrap();
    root
}

fn blocked(source: &str, code: &str) {
    let tmp = project(source, PRIVATE);
    let output = response(
        tmp.path(),
        &[
            "run",
            "private.csv",
            "--json",
            "--out",
            "report",
            "--approve=deadbeef",
        ],
        3,
    );
    assert_eq!(output["code"], code);
    assert!(!tmp.path().join("report").exists());
}

#[test]
fn help_and_version() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &[][..],
        &["--help"],
        &["demo", "--help"],
        &["run", "--help"],
        &["init", "--help"],
        &["--version"],
    ] {
        let out = run(dir.path(), args);
        assert!(out.status.success());
        assert!(!out.stdout.is_empty());
        assert!(out.stderr.is_empty());
    }
}

#[test]
fn bad_invocations_do_not_echo_inputs() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &["demo", "--rows", "1", "--json"][..],
        &["demo", "--rows", "1000001", "--json"],
        &["run", "Canary773", "--json"],
        &["demo", "--approve", "a", "--json"],
        &["demo", "--timeout", "nan", "--json"],
        &["demo", "--repeat", "1", "--json"],
        &["demo", "--max-tests", "0", "--json"],
        &["run", "--json"],
        &["demo", "--timeout", "Canary773", "--json"],
    ] {
        response(dir.path(), args, 2);
    }
}

#[test]
fn starter_runs_from_a_folder_with_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let args = ["init", "trial space"];
    assert!(run(dir.path(), &args).status.success());
    assert_eq!(run(dir.path(), &args).status.code(), Some(4));
    let out = run(
        dir.path(),
        &[
            "run",
            "trial space/customers.csv",
            "-r",
            "trial space/repro.toml",
            "--plain",
        ],
    );
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    for part in [
        "Review ID",
        r"demo-17\u0020",
        "Preview only",
        "Public words   none",
        "FAIL customer-merge",
        "Control   PASS",
    ] {
        assert!(text.contains(part));
    }
    assert!(!text.contains("member-") && !text.contains('\x1b'));
}

#[test]
fn demo_20000_preview_approved_export_and_replay() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let args = ["demo", "--rows", "20000", "--json"];
    let preview = response(root, &args, 0);
    assert_eq!(preview["after"], serde_json::json!({"rows":2,"columns":1}));
    assert_eq!(
        preview["before"],
        serde_json::json!({"rows":20000,"columns":4})
    );
    assert!(preview["tests"].as_u64().unwrap() <= 16);
    assert_eq!(preview["status"], "review");
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    let id = preview["review_id"].as_str().unwrap();
    assert_eq!(id.len(), 64);
    let mut export = args.to_vec();
    export.extend(["--out", "reviewed folder", "--approve", id]);
    let result = response(root, &export, 0);
    assert_eq!(result["status"], "exported");
    assert_eq!(preview["files"], result["files"]);
    let folder = root.join("reviewed folder");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
    for (name, text) in preview["files"].as_object().unwrap() {
        assert_eq!(
            fs::read_to_string(folder.join(name)).unwrap(),
            text.as_str().unwrap()
        );
        assert!(!text.as_str().unwrap().contains("member-"));
    }
    let instructions = preview["files"]["README.md"].as_str().unwrap();
    let commands: Vec<_> = instructions
        .split("```sh\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
        .lines()
        .collect();
    assert_eq!(commands.len(), 2);
    for (cmd, want) in commands.iter().zip(["FAIL customer-merge", "PASS"]) {
        let mut argv = cmd.split_whitespace();
        let out = Command::new(argv.next().unwrap())
            .args(argv)
            .current_dir(&folder)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim_end(), want);
    }
}

#[test]
fn missing_and_stale_approval_never_write() {
    let tmp = tempfile::tempdir().unwrap();
    for (more, want) in [
        (&[][..], "approval"),
        (&["--approve", "deadbeef"], "changed"),
    ] {
        let mut args = vec!["demo", "--json", "--out", "out"];
        args.extend_from_slice(more);
        assert_eq!(response(tmp.path(), &args, 4)["code"], want);
        assert!(!tmp.path().join("out").exists());
    }
}

#[test]
fn missing_approval_stops_before_running_the_check() {
    let dir = project(
        "import os\nopen(os.environ['TZ'], 'w').close()\nprint('PASS')",
        PRIVATE,
    );
    for mode in ["--json", "--plain"] {
        let out = run(dir.path(), &["run", "private.csv", "--out", "report", mode]);
        assert!(!dir.path().join("flip").exists(), "check ran in {mode}");
        assert!(!dir.path().join("report").exists());
        assert_eq!(out.status.code(), Some(4));
        if mode == "--json" {
            let error: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(error["code"], "approval");
            assert_eq!(error["message"], "Export requires explicit approval.");
            assert!(out.stderr.is_empty());
        } else {
            assert!(out.stdout.is_empty());
            assert!(
                String::from_utf8(out.stderr)
                    .unwrap()
                    .contains("[approval]")
            );
        }
    }
}

#[test]
fn existing_destination_stops_before_any_check() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("exists")).unwrap();
    fs::write(tmp.path().join("exists/keep"), "unchanged").unwrap();
    let args = ["demo", "--max-tests", "1", "--out", "exists", "--json"];
    assert_eq!(response(tmp.path(), &args, 4)["code"], "destination");
    assert_eq!(
        fs::read(tmp.path().join("exists/keep")).unwrap(),
        b"unchanged"
    );
    let args = ["run", "private.csv", "--out", "exists/keep", "--json"];
    assert_eq!(response(tmp.path(), &args, 4)["code"], "destination");
}

#[test]
fn unchecked_recipes_cannot_inject_commands_or_metadata() {
    let tmp = project("print('PASS')", PRIVATE);
    for recipe in [
        "[\n".into(),
        "command='shell'".into(),
        format!("{SAMPLE}\nextra=1"),
        SAMPLE.replace("customer-merge", "bad word"),
        SAMPLE.replace("check.py", "../check.py"),
        SAMPLE.replace("python", "bash"),
        SAMPLE.replace("{csv}", "{csv2}"),
        SAMPLE.replace("check.py", "CON.py"),
        SAMPLE.replace("[\"customer_id\"]", "false"),
        SAMPLE.replace("delimiter = \",\"", "delimiter = \"ab\""),
        SAMPLE.replace("expected =", "expected = \"\"\n#"),
        SAMPLE.replace("\"{csv}\"", "\"{csv}\", \"{csv}\""),
        SAMPLE.replace("\"{csv}\"", "\"{csv}\", \"--shell\""),
        SAMPLE.replace("\"{csv}\"", "\"{csv}\", \"x;echo\""),
        SAMPLE.replace("\"{csv}\"", "\"{csv}\", \"{csv01}\""),
        SAMPLE.replace("customer-merge", "target@invalid"),
    ] {
        fs::write(tmp.path().join("repro.toml"), recipe).unwrap();
        response(tmp.path(), &["run", "private.csv", "--json"], 2);
    }
}

#[test]
fn invalid_and_oversized_scripts() {
    let tmp = project("", PRIVATE);
    for bytes in [
        vec![255],
        vec![b'x'; 65537],
        b"# coding: latin-1\npass".to_vec(),
    ] {
        fs::write(tmp.path().join("check.py"), bytes).unwrap();
        response(tmp.path(), &["run", "private.csv", "--json"], 2);
    }
}

#[test]
fn wrong_failures_crashes_and_noisy_output_are_rejected() {
    for (source, code) in [
        (
            "print('FAIL customer-merge'); raise SystemExit(1)",
            "test_error",
        ),
        ("raise RuntimeError('sensitive log')", "test_error"),
        ("print('FAIL other')", "other_failure"),
        ("print('FAIL customer-merge\\nPASS')", "other_failure"),
        ("print('PASS')", "pass"),
        ("print('INVALID')", "invalid"),
        ("print('X'*5000000)", "test_error"),
    ] {
        blocked(source, code);
    }
}

#[test]
fn stderr_and_paths_are_not_disclosed() {
    let tmp = project(
        "import sys\nprint('DO_NOT_ECHO', file=sys.stderr)\nraise SystemExit(1)",
        PRIVATE,
    );
    let out = run(
        tmp.path(),
        &[
            "run",
            "private.csv",
            "--out",
            "nothing",
            "--approve=deadbeef",
        ],
    );
    assert_eq!(out.status.code(), Some(3));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(!err.contains("DO_NOT_ECHO"));
    assert!(!err.contains(tmp.path().to_str().unwrap()));
    assert!(!tmp.path().join("nothing").exists());
}

#[test]
fn timeout_stops_a_check_and_its_child() {
    for source in [
        "import time\ntime.sleep(8)",
        "import sys,subprocess\nsubprocess.Popen([sys.executable,'-I','-c','import time; time.sleep(8)'])\nprint('FAIL customer-merge')",
    ] {
        let dir = project(source, PRIVATE);
        let staging = dir.path().join("staging");
        fs::create_dir(&staging).unwrap();
        let start = Instant::now();
        let out = Command::new(BIN)
            .current_dir(dir.path())
            .env("TMP", &staging)
            .env("TEMP", &staging)
            .env("TMPDIR", &staging)
            .args(["run", "private.csv", "--json", "--timeout", "0.4"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3));
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value["code"], "timeout");
        assert_eq!(fs::read_dir(staging).unwrap().count(), 0);
        assert!(start.elapsed().as_secs() < 6);
    }
}

#[test]
fn repeat_and_process_budget_are_enforced() {
    let root = tempfile::tempdir().unwrap();
    let value = response(
        root.path(),
        &["demo", "--json", "--repeat", "3", "--max-tests", "2"],
        3,
    );
    assert_eq!(value["code"], "budget");
}

#[test]
fn modified_input_is_blocked() {
    blocked(
        "import sys\nopen(sys.argv[1],'w').close()\nprint('FAIL customer-merge')",
        "modified",
    );
}

#[test]
fn real_process_flakiness_is_blocked() {
    blocked(
        "import os\nfrom pathlib import Path\np=Path(os.environ['TZ'])\nprint('PASS' if p.exists() else 'FAIL customer-merge')\np.touch()",
        "unstable",
    );
}

#[test]
fn tests_run_in_fresh_scrubbed_directories() {
    let source = r#"import os
assert "FR_PRIVATE" not in os.environ
assert set(os.listdir())=={"input.csv","check.py"}
assert os.path.samefile(os.getcwd(), os.environ["HOME"])
open("extra.log","w").write("dummy")
print("FAIL customer-merge")
"#;
    let root = project(source, PRIVATE);
    let value = response(
        root.path(),
        &["run", "private.csv", "--json", "--max-tests", "2"],
        3,
    );
    assert_eq!(value["code"], "budget");
}

#[test]
fn no_pass_no_export() {
    blocked("print('FAIL customer-merge')", "control");
    blocked(
        "import sys\ns=open(sys.argv[1]).read().splitlines()\nprint('FAIL customer-merge' if len(s)>1 and s[1] else 'INVALID')",
        "control",
    );
}

#[test]
fn a_required_private_value_blocks_replacement() {
    blocked(
        "import sys\ns=open(sys.argv[1]).read()\nprint('FAIL customer-merge' if ''.join(('Can','ary773')) in s else 'PASS')",
        "replacement",
    );
}

#[test]
fn unchanged_structural_input_is_blocked() {
    let source = r#"import csv, sys
rows = list(csv.reader(open(sys.argv[1])))
print("FAIL customer-merge" if len(rows)==2 and rows[1]==[""] else "PASS")
"#;
    for raw in ["customer_id\n\"\"\n", "\"customer_id\"\n\"\"\n"] {
        let dir = project(source, raw);
        fs::write(dir.path().join("repro.toml"), SAMPLE).unwrap();
        assert_eq!(
            response(dir.path(), &["run", "private.csv", "--json"], 3)["code"],
            "unchanged"
        );
    }
}

#[test]
fn byte_sensitive_import_must_survive_reserialization() {
    let dir = project(
        "import sys\nprint('FAIL customer-merge' if '\"' in open(sys.argv[1]).read() else 'PASS')",
        "record_key\n\"Canary773\"\n",
    );
    assert_eq!(
        response(dir.path(), &["run", "private.csv", "--json"], 3)["code"],
        "roundtrip"
    );
}

#[test]
fn replay_detects_filename_dependencies_and_logs() {
    for (prefix, code) in [
        (
            "import sys\nif sys.argv[1].startswith('failing'):\n print('PASS')\n raise SystemExit()\n",
            "replay",
        ),
        (
            "open('debug.log','w').write('private log')\n",
            "side_effect",
        ),
    ] {
        let dir = project(
            &format!("{prefix}{CHECK}"),
            "customer_id\nCanary773\nCanary773 \n",
        );
        fs::write(dir.path().join("repro.toml"), SAMPLE).unwrap();
        assert_eq!(
            response(dir.path(), &["run", "private.csv", "--json"], 3)["code"],
            code
        );
    }
}

#[test]
fn linked_slots_can_be_reordered() {
    let source = r#"import csv,sys
b,public,a=sys.argv[1:]
assert public=="public"
a,b=[list(csv.reader(open(p,newline="")))[1:] for p in (a,b)]
if not a or not b or len(a[0])<2 or len(b[0])<2:
    print("INVALID")
elif a[0][0]==b[0][0] and a[0][1]>b[0][1]:
    print("FAIL customer-merge")
else:
    print("PASS")
"#;
    let dir = project(source, "sku_ref,arrival\nCanary773,2020-12-09\n");
    fs::write(
        dir.path().join("second.csv"),
        "item_ref,dispatch\nCanary773,2019-06-30\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("repro.toml"),
        SAMPLE
            .replace("[\"customer_id\"]", "[]")
            .replace("\"{csv}\"", "\"{csv2}\", \"public\", \"{csv}\""),
    )
    .unwrap();
    assert_eq!(
        response(dir.path(), &["run", "private.csv", "--json"], 2)["code"],
        "inputs"
    );
    let v = response(
        dir.path(),
        &["run", "private.csv", "second.csv", "--json"],
        0,
    );
    assert_eq!(v["files"].as_object().unwrap().len(), 6);
    assert!(!v.to_string().contains("Canary"));
    assert!(
        v["files"]["README.md"]
            .as_str()
            .unwrap()
            .contains("failing2.csv public failing.csv")
    );
}

#[test]
fn invalid_customer_examples_are_not_successes() {
    for raw in [
        "customer_id\nx\nx\n",
        "customer_id\nx\n",
        "customer_id\nx \nx  \n",
        "customer_id,customer_id\n1,x\n2,x \n",
        "customer_id\n  \nx\n",
    ] {
        let root = project(CHECK, raw);
        fs::write(root.path().join("repro.toml"), SAMPLE).unwrap();
        assert_eq!(
            response(root.path(), &["run", "private.csv", "--json"], 3)["code"],
            "invalid"
        );
    }
}

#[test]
fn dates_reproduce_when_the_check_rejects_future_values() {
    let script = r#"import sys
from datetime import date
values = open(sys.argv[1]).read().splitlines()[1:]
if len(values) != 2 or max(values) > date.today().isoformat():
    print("INVALID")
else:
    print("FAIL customer-merge" if values[0] > values[1] else "PASS")
"#;
    let dir = project(script, "event_day\n2018-09-30\n2016-01-01\n");
    let review = response(dir.path(), &["run", "private.csv", "--json"], 0);
    assert_eq!(review["control"], "PASS");
}

#[test]
fn long_digit_fields_reproduce_without_panicking() {
    for width in [65_536, 130_000] {
        let digits = "9".repeat(width);
        let dir = project(CHECK, &format!("customer_id\n{digits}\n\"{digits} \"\n"));
        fs::write(dir.path().join("repro.toml"), SAMPLE).unwrap();
        let review = response(dir.path(), &["run", "private.csv", "--json"], 0);
        let csv = review["files"]["failing.csv"].as_str().unwrap();
        assert_eq!(csv.lines().nth(1).unwrap().len(), width);
        assert!(!csv.contains(&digits));
    }
}

#[test]
fn short_literals_and_combined_identifiers_are_screened() {
    for source in [
        "key = 'Can' 'ary773'",
        "key = 'Can' + 'ary773'",
        r"key = 'Can\x61ry773'",
        "key = 'Ｃａｎａｒｙ７７３'",
    ] {
        blocked(source, "disclosure");
    }
}

#[test]
fn source_values_in_removed_columns_block_export() {
    let dir = project(
        &format!("{CHECK}\n# Canary773"),
        "customer_id,memo\nOrchid,Canary773\nOrchid ,untouched\n",
    );
    fs::write(dir.path().join("repro.toml"), SAMPLE).unwrap();
    let result = response(dir.path(), &["run", "private.csv", "--json"], 3);
    assert_eq!(result["code"], "disclosure");
}

fn starter_with_word(word: &str) -> TempDir {
    let csv = format!("customer_id,zzq\na-real-1,{word}\nb-real-2,{word}\n\"b-real-2 \",{word}\n");
    let dir = project(CHECK, &csv);
    fs::write(dir.path().join("repro.toml"), SAMPLE).unwrap();
    dir
}

#[test]
fn fixed_instructions_and_filenames_do_not_block_reviews() {
    for word in [
        "review",
        "replay",
        "control",
        "privacy",
        "folder",
        "before",
        "following",
        "matching",
        "observed",
        "failing.csv",
        "check.py",
    ] {
        let dir = starter_with_word(word);
        let review = response(dir.path(), &["run", "private.csv", "--json"], 0);
        assert_eq!(review["status"], "review", "{word}");
        assert_eq!(review["public_words"], serde_json::json!([]));
    }
}

#[test]
fn public_words_are_explicit_and_visible_in_both_reviews() {
    for word in ["IN", "open", "true"] {
        let dir = starter_with_word(word);
        let args = ["run", "private.csv", "--json"];
        let error = response(dir.path(), &args, 3);
        assert_eq!(error["code"], "disclosure");
        assert!(error["message"].as_str().unwrap().contains("script"));
        assert!(error["hint"].as_str().unwrap().contains("public_words"));
        fs::write(
            dir.path().join("repro.toml"),
            format!("{SAMPLE}\npublic_words = [\"{word}\"]"),
        )
        .unwrap();
        let review = response(dir.path(), &args, 0);
        assert_eq!(review["public_words"], serde_json::json!([word]));
        let plain = run(dir.path(), &["run", "private.csv", "--plain"]);
        assert!(plain.status.success());
        assert!(
            String::from_utf8(plain.stdout)
                .unwrap()
                .lines()
                .any(|line| line.trim() == format!("Public words   \"{word}\""))
        );
    }
}

#[test]
fn plain_review_distinguishes_public_words_from_list_syntax() {
    let dir = starter_with_word("none");
    let words = r#"public_words = ['none', 'blue, sky', 'say "hi"', 'tail ']"#;
    fs::write(dir.path().join("repro.toml"), format!("{SAMPLE}\n{words}")).unwrap();
    let plain = run(dir.path(), &["run", "private.csv", "--plain"]);
    assert!(plain.status.success());
    let text = String::from_utf8(plain.stdout).unwrap();
    assert!(text.contains(r#"Original headers kept   "customer_id""#));
    assert!(text.contains(r#"Public words   "blue, sky", "none", "say \"hi\"", "tail\u0020""#));
}

#[test]
fn disclosure_reports_only_the_source_coordinates_and_part() {
    for (part, script, recipe) in [
        ("script", "print('Canary773')", SAMPLE.to_owned()),
        ("script", "# Canary773", SAMPLE.to_owned()),
        ("expected", "", SAMPLE.replace("survive", "Canary773")),
        ("actual", "", SAMPLE.replace("removes", "Canary773")),
        (
            "requires",
            "",
            format!("{SAMPLE}\nrequires = 'needs Canary773'"),
        ),
        (
            "argument",
            "",
            SAMPLE.replace("\"{csv}\"", "\"{csv}\", \"Canary773\""),
        ),
        (
            "heading",
            "",
            SAMPLE.replace("[\"customer_id\"]", "[\"Canary773\"]"),
        ),
    ] {
        let dir = project(
            script,
            if part == "heading" {
                "Canary773\nabc\n"
            } else {
                "customer_id\nabc\n"
            },
        );
        fs::write(
            dir.path().join("second.csv"),
            "x,HiddenColumn\n1,y\n2,Canary773\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("repro.toml"),
            recipe.replace("\"{csv}\"", "\"{csv}\", \"{csv2}\""),
        )
        .unwrap();
        let error = response(
            dir.path(),
            &["run", "private.csv", "second.csv", "--json"],
            3,
        );
        assert_eq!(error["code"], "disclosure");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(part), "{message}");
        assert!(message.contains("CSV 2, column 2, row 3"), "{message}");
        assert!(!error.to_string().contains("HiddenColumn"));
    }
}

#[test]
fn risk_and_invisible_disclosures_name_the_recipe_field_without_echoing_it() {
    let dir = project("print('PASS')", PRIVATE);
    let recipe = SAMPLE.replace("[\"customer_id\"]", "[]");
    for (field, settings) in [
        ("expected", recipe.replace("survive", "Canary@example.org")),
        ("actual", recipe.replace("removes", "Canary\u{200b}")),
        ("requires", format!("{recipe}\nrequires = '/home/Canary'")),
        (
            "public_words",
            format!("{recipe}\npublic_words = ['Canary\u{202e}']"),
        ),
    ] {
        fs::write(dir.path().join("repro.toml"), settings).unwrap();
        let error = response(dir.path(), &["run", "private.csv", "--json"], 3);
        assert_eq!(error["code"], "disclosure");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(field), "{message}");
        assert!(!message.contains("line"));
    }
}

#[test]
fn script_disclosures_report_the_source_line_without_echoing_it() {
    for last in [
        "# Canary@example.org",
        "# Canary\u{202e}",
        r"open('\x2fhome/Canary')",
        r"open('/ho' + 'me/Canary')",
    ] {
        let script = format!("# üﬃ\r\ns = '\\x0a'\r\n{last}\r\n");
        let dir = project(&script, PRIVATE);
        let error = response(dir.path(), &["run", "private.csv", "--json"], 3);
        assert_eq!(error["code"], "disclosure");
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("script") && message.contains("line 3"),
            "{message}"
        );
        assert!(!message.contains('\u{202e}'));
    }
}

#[test]
fn public_words_never_exempt_longer_values_or_secrets() {
    let dir = project(
        "# open-account-smith",
        "record_key\nopen\nopen-account-smith\n",
    );
    let recipe = SAMPLE.replace("[\"customer_id\"]", "[]");
    for word in ["open", "someone@example.org", "/home/example/file"] {
        fs::write(
            dir.path().join("repro.toml"),
            format!("{recipe}\npublic_words = ['{word}']"),
        )
        .unwrap();
        if word != "open" {
            fs::write(dir.path().join("check.py"), "print('PASS')").unwrap();
        }
        let error = response(dir.path(), &["run", "private.csv", "--json"], 3);
        assert_eq!(error["code"], "disclosure");
        assert!(!error.to_string().contains("smith"));
    }
}

#[test]
fn output_match_locates_a_removed_cell_and_respects_exact_public_words() {
    let dir = starter_with_word("demo-1");
    let args = ["run", "private.csv", "--json"];
    let error = response(dir.path(), &args, 3);
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("output file") && message.contains("CSV 1, column 2, row 2"),
        "{message}"
    );
    assert!(!message.contains("demo-1"));
    fs::write(
        dir.path().join("repro.toml"),
        format!("{SAMPLE}\npublic_words = ['ＤＥＭＯ-1']"),
    )
    .unwrap();
    assert_eq!(response(dir.path(), &args, 0)["status"], "review");
}

#[test]
fn readme_substitutions_are_checked_against_removed_headings() {
    let dir = project(CHECK, "customer_id,column 1\nabc,zzq\nabc ,zzq\n");
    let path = dir.path().join("repro.toml");
    let args = ["run", "private.csv", "--json"];
    fs::write(&path, SAMPLE).unwrap();
    let error = response(dir.path(), &args, 3);
    assert_eq!(error["code"], "disclosure");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("output file 1") && message.contains("CSV 1, column 2, row 1"));
    fs::write(path, format!("{SAMPLE}\npublic_words = ['COLUMN 1']")).unwrap();
    assert_eq!(response(dir.path(), &args, 0)["status"], "review");
}

#[test]
fn public_words_do_not_keep_original_cells_or_headings() {
    let dir = project(CHECK, "customer_id,value\nopen,first\nopen ,second\n");
    let args = ["run", "private.csv", "--json"];
    fs::write(
        dir.path().join("repro.toml"),
        format!("{SAMPLE}\npublic_words = ['OPEN']"),
    )
    .unwrap();
    let error = response(dir.path(), &args, 3);
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("CSV 1, column 2, row 1")
    );
    fs::write(
        dir.path().join("repro.toml"),
        format!("{SAMPLE}\npublic_words = ['OPEN', 'value']"),
    )
    .unwrap();
    let review = response(dir.path(), &args, 0);
    for name in ["failing.csv", "control.csv"] {
        let csv = review["files"][name].as_str().unwrap();
        assert!(!csv.contains("open") && !csv.contains("value"));
    }
}

#[test]
fn readme_matches_must_be_entirely_fixed_to_be_exempt() {
    for (word, args, status) in [
        ("failing.csv Canary773", "\"{csv}\", \"Canary773\"", 3),
        ("Blue Orchid", "\"Blue\", \"{csv}\", \"Orchid\"", 0),
        ("Blue Orchid", "\"{csv}\", \"Blue\", \"Orchid\"", 3),
    ] {
        let dir = starter_with_word(word);
        fs::write(
            dir.path().join("repro.toml"),
            SAMPLE.replace("\"{csv}\"", args),
        )
        .unwrap();
        fs::write(
            dir.path().join("check.py"),
            CHECK.replace(
                "sys.argv[1]",
                "next(s for s in sys.argv if s.endswith('.csv'))",
            ),
        )
        .unwrap();
        let result = response(dir.path(), &["run", "private.csv", "--json"], status);
        if status != 0 {
            assert_eq!(result["code"], "disclosure");
        }
    }
}

#[test]
fn private_workspace_is_removed_after_errors() {
    let dir = project("raise RuntimeError('error')", PRIVATE);
    let temp = dir.path().join("private");
    fs::create_dir(&temp).unwrap();
    let result = Command::new(BIN)
        .current_dir(dir.path())
        .args(["run", "private.csv", "--json"])
        .env("TEMP", &temp)
        .env("TMP", &temp)
        .env("TMPDIR", &temp)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(3));
    assert_eq!(fs::read_dir(temp).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn symlinked_inputs_are_refused() {
    let dir = project("print('PASS')", PRIVATE);
    std::os::unix::fs::symlink("private.csv", dir.path().join("alias.csv")).unwrap();
    assert_eq!(
        response(dir.path(), &["run", "alias.csv", "--json"], 2)["code"],
        "read"
    );
}

#[test]
fn rejected_collision_shortcut_falls_back() {
    let mut raw = String::from("customer_id,other\nx,y\nx ,z\n");
    for n in 0..30 {
        raw.push_str(&format!("order{n},code{n}\n"));
    }
    raw.push_str("final,tail\nfinal ,tail\n");
    let source = r#"import csv,sys
rows=list(csv.reader(open(sys.argv[1])))[1:]
if len(rows)<2 or len(rows[0])!=2 or rows[-1][1]!=rows[-2][1]:
 print("INVALID")
else:
 print("FAIL customer-merge" if rows[-1][0]==rows[-2][0]+" " else "PASS")
"#;
    let dir = project(source, &raw);
    let v = response(dir.path(), &["run", "private.csv", "--json"], 0);
    assert_eq!(v["after"], serde_json::json!({"rows":2,"columns":2}));
}

#[test]
fn a_missing_interpreter_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let output = Command::new(BIN)
        .args(["demo", "--json"])
        .env("PATH", tmp.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["code"],
        "runtime"
    );
}

#[test]
fn installed_interpreters_replay_both_outcomes() {
    let scripts = [
        (
            "node",
            "js",
            r#"const rows = require("fs").readFileSync(process.argv[2], "utf8").split(/\r?\n/).slice(1).filter(Boolean);
console.log(rows.length !== 2 || rows[0] === rows[1] ? "INVALID" :
    rows[0] + " " === rows[1] ? "FAIL customer-merge" : "PASS");
"#,
        ),
        (
            "ruby",
            "rb",
            r#"rows = File.readlines(ARGV[0], chomp: true).drop(1)
if rows.length != 2 || rows[0] == rows[1]
  puts "INVALID"
else
  puts(rows[0] + " " == rows[1] ? "FAIL customer-merge" : "PASS")
end
"#,
        ),
        (
            "perl",
            "pl",
            r#"use strict;
open my $fh, "<", $ARGV[0] or die;
my @rows = <$fh>;
shift @rows;
chomp @rows;
print (@rows != 2 || $rows[0] eq $rows[1] ? "INVALID" :
  $rows[0]." " eq $rows[1] ? "FAIL customer-merge" : "PASS");
"#,
        ),
    ];
    for (runtime, extension, source) in scripts {
        if Command::new(runtime).arg("--version").output().is_err() {
            continue;
        }
        let dir = project("", "record_key\nCanary773\nCanary773 \n");
        let name = format!("check.{extension}");
        fs::write(dir.path().join(&name), source).unwrap();
        fs::write(
            dir.path().join("repro.toml"),
            SAMPLE
                .replace("python", runtime)
                .replace("check.py", &name)
                .replace("[\"customer_id\"]", "[]"),
        )
        .unwrap();
        let v = response(dir.path(), &["run", "private.csv", "--json"], 0);
        assert_eq!(v["control"], "PASS");
        assert_eq!(v["files"][&name], source);
        assert!(!v.to_string().contains("Canary"));
    }
}

#[test]
fn non_interactive_export_needs_review_even_in_plain_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let out = run(tmp.path(), &["demo", "--plain", "--out", "out"]);
    assert_eq!(out.status.code(), Some(4));
    assert!(String::from_utf8(out.stderr).unwrap().contains("approval"));
    assert!(!tmp.path().join("out").exists());
}

#[test]
fn scripts_cannot_change_in_between_review_and_approval() {
    let tmp = project(CHECK, "customer_id\nCanary773\nCanary773 \n");
    let path = tmp.path();
    fs::write(path.join("repro.toml"), SAMPLE).unwrap();
    let review = response(path, &["run", "private.csv", "--json"], 0);
    fs::write(path.join("check.py"), format!("{CHECK}\n# harmless edit\n")).unwrap();
    let id = review["review_id"].as_str().unwrap();
    let blocked = response(
        path,
        &[
            "run",
            "private.csv",
            "--json",
            "--out",
            "stale",
            "--approve",
            id,
        ],
        4,
    );
    assert_eq!(blocked["code"], "changed");
    assert!(!path.join("stale").exists());
}

#[test]
fn each_control_attempt_starts_from_the_failing_example() {
    let check = r#"import csv,sys
rows=list(csv.reader(open(sys.argv[1])))[1:]
if not rows or len(rows[0]) < 2 or not rows[0][0]:
    print("INVALID")
elif rows[0][0].endswith(" ") and rows[0][1].endswith(" "):
    print("FAIL customer-merge")
elif rows[0][0].endswith(" "):
    print("PASS")
else:
    print("INVALID")
"#;
    let dir = project(check, "primary_ref,backup_ref\nCanary773 ,Orchard \n");
    let result = response(dir.path(), &["run", "private.csv", "--json"], 0);
    assert_eq!(result["edit"]["column"], 1);
    assert_eq!(
        result["files"]["failing.csv"]
            .as_str()
            .unwrap()
            .split(',')
            .nth(1),
        result["files"]["control.csv"]
            .as_str()
            .unwrap()
            .split(',')
            .nth(1)
    );
}

#[test]
fn review_size_and_deadline_block_before_export() {
    let script = "import time\ntime.sleep(5)\nprint('FAIL customer-merge')";
    let tmp = project(script, PRIVATE);
    let dir = tmp.path();
    let args = ["run", "private.csv", "--total-timeout", "1", "--json"];
    assert_eq!(response(dir, &args, 3)["code"], "total_timeout");
    let args = ["demo", "--max-review-bytes", "1", "--json"];
    assert_eq!(response(dir, &args, 3)["code"], "review_size");
    for flag in ["--total-timeout", "--max-review-bytes"] {
        let result = response(dir, &["demo", flag, "0", "--json"], 2);
        assert_eq!(result["code"], "usage");
    }
}

#[cfg(unix)]
#[test]
fn signals_stop_the_check_and_remove_private_staging() {
    use std::{thread, time::Duration};

    fn kill(signal: &str, pid: u32) -> bool {
        Command::new("kill")
            .arg(signal)
            .arg(pid.to_string())
            .output()
            .unwrap()
            .status
            .success()
    }

    let script = r#"import os, sys, time
assert open(sys.argv[1]).read().splitlines()[1]
with open('check.pid', 'w') as f:
    print(os.getpid(), file=f)
time.sleep(15)
"#;
    for signal in ["-INT", "-TERM", "-HUP"] {
        let dir = project(script, PRIVATE);
        let staging = dir.path().join("staging");
        fs::create_dir(&staging).unwrap();
        let mut cli = Command::new(BIN)
            .current_dir(dir.path())
            .env("TMPDIR", &staging)
            .args(["run", "private.csv", "--json"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        // Synchronize on a running check with the private copy already staged.
        let start = Instant::now();
        let check = loop {
            if let Some(entry) = fs::read_dir(&staging).unwrap().next()
                && let Ok(pid) = fs::read_to_string(entry.unwrap().path().join("check.pid"))
                && let Ok(pid) = pid.trim().parse::<u32>()
            {
                break pid;
            }
            if start.elapsed() > Duration::from_secs(8) || cli.try_wait().unwrap().is_some() {
                let _ = cli.kill();
                let _ = cli.wait();
                panic!("check failed to start for {signal}");
            }
            thread::sleep(Duration::from_millis(10));
        };
        let sent = kill(signal, cli.id());
        let status = cli.wait().unwrap();
        let survived = kill("-0", check);
        if survived {
            kill("-KILL", check);
        }
        assert!(sent && !survived, "{signal} did not stop the check");
        assert_eq!(status.code(), Some(130), "{signal}");
        assert_eq!(fs::read_dir(staging).unwrap().count(), 0, "{signal}");
    }
}

#[cfg(unix)]
#[test]
fn signals_cancel_the_export_prompt_without_enter() {
    let dir = tempfile::tempdir().unwrap();
    let test = r#"
import os, pty, select, signal, sys, time

for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
    pid, terminal = pty.fork()
    if pid == 0:
        os.execl(sys.argv[1], sys.argv[1], "demo", "--rows", "2", "--plain", "--out", "report")
    try:
        output = b""
        deadline = time.monotonic() + 30
        while b"Type export to write these files" not in output:
            ready, _, _ = select.select([terminal], [], [], max(0, deadline - time.monotonic()))
            assert ready, "timed out waiting for export prompt"
            chunk = os.read(terminal, 4096)
            assert chunk, "CLI exited before the export prompt"
            output += chunk
        if sig == signal.SIGINT:
            os.write(terminal, b"\x03")
        else:
            os.kill(pid, sig)
        deadline = time.monotonic() + 3
        while True:
            done, status = os.waitpid(pid, os.WNOHANG)
            if done:
                pid = None
                break
            assert time.monotonic() < deadline, f"prompt ignored {sig.name}"
            time.sleep(0.01)
        assert os.waitstatus_to_exitcode(status) == 130, (sig.name, status)
        assert not os.path.exists("report"), sig.name
    finally:
        if pid is not None:
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
        os.close(terminal)
"#;
    let status = ["python3", "python"]
        .into_iter()
        .find_map(|python| {
            Command::new(python)
                .current_dir(dir.path())
                .args(["-I", "-B", "-c", test, BIN])
                .status()
                .ok()
        })
        .expect("Python is required for the terminal test");
    assert!(status.success());
}
