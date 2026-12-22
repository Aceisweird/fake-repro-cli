"""Independent acceptance tests for the paired repair exercise."""

import csv
import io

import pandas as pd


def score(module):
    def dup():
        for data in ("a,b,a\nx,y,z\n", '"a,b",c,"a,b"\n3,2,1\n', "key,key\n"):
            try:
                module.records(data)
            except ValueError:
                continue
            return False
        return module.records('x,y\n"red,blue",z\n') == [{"x": "red,blue", "y": "z"}]

    def delimiter(sep):
        regular = [
            'code,detail\n1,"a;b"\n2,"a,b"\n',
            "ref;entry\na;d\nb;f\n",
            "one|two\n1|3\n2|4\n",
        ]
        extra = {
            "|": "brand|title\nLake| 'lapel\nShore|' lining\n",
            ";": "a;b;c\n4;['blue', 'gold', 'crimson'];box\n5;['mint'];bin\n",
        }
        return module.separator(extra[sep]) == sep and all(
            module.separator(s) == d for s, d in zip(regular, ",;|", strict=True)
        )

    def zeros():
        result = module.items("sku,qty\n00007,3\n09100,4\n")
        return (
            list(result["sku"]) == ["00007", "09100"]
            and list(result["qty"]) == [3, 4]
            and pd.api.types.is_integer_dtype(result["qty"])
        )

    def nul():
        for data in ('id,note\nzz,"ab\0cd,ef"\npp,x\n', "id,note\nzz,\0mid\0a\npp,\n"):
            expected = list(csv.reader(io.StringIO(data)))[1:]
            if module.labels(data).values.tolist() != expected:
                return False
        return True

    results = {}
    for name, fn in zip(
        ("duplicate", "pipe", "semicolon", "zeros", "nul"),
        (dup, lambda: delimiter("|"), lambda: delimiter(";"), zeros, nul),
        strict=True,
    ):
        try:
            results[name] = bool(fn())
        except (AttributeError, TypeError, IndexError, ValueError, KeyError, csv.Error):
            results[name] = False
    return results
