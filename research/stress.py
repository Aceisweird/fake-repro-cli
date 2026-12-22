"""In-memory randomized checks. No external input."""

from hypothesis import given, settings
from hypothesis import strategies as st

from fakerepro.privacy import Guard, controls, invent, values
from fakerepro.table import Table

cell = st.text(alphabet="ab XY19ßéあ\t\r\n\x00\"',;|+()[]🍋", max_size=12)


@settings(max_examples=1000, deadline=None)
@given(
    st.sampled_from([",", "|", "\t", ";"]),
    st.sampled_from(["\n", "\r", "\r\n"]),
    st.booleans(),
    st.booleans(),
    st.lists(st.tuples(cell, cell), min_size=1, max_size=5),
)
def roundtrip(sep, newline, bom, end, rows):
    t = Table(("first_key", "second_key"), tuple(rows), sep, newline, bom, end)
    assert Table.parse(t.encode(), sep) == t
    guard = Guard(frozenset(k.strip().casefold() for k in values((t,)) if k.strip()), frozenset())
    fake = invent((t,), guard, 0)
    if fake is None:
        return
    assert guard.safe(fake)
    assert Table.parse(fake[0].encode(), sep) == fake[0]
    for original, invented in zip(values((t,)), values(fake), strict=True):
        assert (original == "") == (invented == "")
        assert original == "" or original != invented
    for control, edit in controls(fake, guard):
        assert guard.safe(control)
        assert edit.old != edit.new
        assert Table.parse(control[0].encode(), sep) == control[0]


if __name__ == "__main__":
    roundtrip()
