"""Messages used here must be safe to display without exposing source data."""


class Blocked(Exception):
    """A step failed closed. No unreviewed bundle is eligible for export."""

    def __init__(self, code: str, message: str, hint: str, status: int = 3) -> None:
        super().__init__(message)
        self.code = code
        self.hint = hint
        self.status = status


def invalid(code: str, message: str, hint: str) -> Blocked:
    return Blocked(code, message, hint, 2)
