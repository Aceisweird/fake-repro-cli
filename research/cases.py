"""Synthetic inputs and hand-written one-field controls. No downloaded datasets."""

from dataclasses import dataclass


@dataclass(frozen=True)
class Case:
    name: str
    issue: str
    data: str
    old: str
    new: str
    expected: str
    actual: str
    delimiter: str = ","

    @property
    def control(self):
        return self.data.replace(self.old, self.new, 1)


CASES = (
    Case(
        "duplicate",
        "python/cpython#61739",
        "parcel_ref,unit_kind,parcel_ref\nRaven,Fleet,Juniper\nOcean,Birch,Fern\n",
        "parcel_ref",
        "other_ref",
        "Read every distinct field or reject duplicate headings.",
        "The last field silently replaces the first.",
    ),
    Case(
        "pipe",
        "python/cpython#88843",
        "sku_ref|memo_field\nSlate| 'hills\nAcorn|' valley\nMarble|Coast\n",
        " 'hills",
        "hills",
        "Choose the pipe separator.",
        "The guessed separator is a space.",
        "|",
    ),
    Case(
        "semicolon",
        "python/cpython#119123",
        "order_ref;tag_group;location_ref\nMaple;['771', '882', '993'];Juniper\nAlder;['336'];Cedar\n",
        "['771', '882', '993']",
        "['771']",
        "Choose the semicolon separator.",
        "The guessed separator is a comma.",
        ";",
    ),
    Case(
        "zeros",
        "pandas-dev/pandas#54665",
        "stock_code,route_ref\n00412,Cinder\n98123,Flint\n46250,Aspen\n",
        "00412",
        "12412",
        "Keep all digits in an identifier.",
        "Numeric inference discards leading zeros.",
    ),
    Case(
        "nul",
        "pandas-dev/pandas#19886",
        "client_label,route_ref\nOrchid\x00Elm,Meadow\nArrow,Prairie\n",
        "\x00",
        "",
        "Keep text after an embedded NUL.",
        "The C parser drops the suffix.",
    ),
    Case(
        "no-control",
        "pandas-dev/pandas#66639",
        "harbor_id,zone_label\nAmber,Eastbay\nBay,Lowland\n",
        "Amber",
        "Sage",
        "Infer the separator.",
        "An unexpected TypeError prevents inference.",
    ),
)
