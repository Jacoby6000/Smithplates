"""Exercise the same generated HTTPX models with each locked Pydantic."""

from types import UnionType
from typing import assert_type

import pytest
from generated.catalog.catalog.model_validation import validate_api_model
from generated.catalog.item import Item
from pydantic import ValidationError


def validate(model_type: type[object] | UnionType, value: object) -> object:
    return assert_type(validate_api_model(model_type=model_type, value=value), object)


item = Item(title="book", count=2)
assert validate(Item, {"title": "book", "count": 2}) == item
assert validate(Item | int, {"title": "book", "count": 2}) == item
assert validate(Item | int, "42") == 42
with pytest.raises(ValidationError):
    validate(Item | int, {"count": 2})
