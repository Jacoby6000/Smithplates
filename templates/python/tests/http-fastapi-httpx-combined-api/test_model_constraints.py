from decimal import Decimal

import pytest
from generated.example.item_details import ItemDetails
from pydantic import ValidationError


def item(**changes: object) -> ItemDetails:
    return ItemDetails.model_validate(
        {
            "name": "Box",
            "package": {"weightKg": 0.1, "dimensions": {"lengthCm": 4, "widthCm": 3, "heightCm": 2}},
            **changes,
        }
    )


def test_defaults_apply_only_to_missing_fields() -> None:
    details = item()
    assert details.quantity == 1
    assert details.fragile is False
    assert details.note == 'Store "upright"\r\nKeep dry'
    assert details.price == Decimal("0.01")
    assert details.labels is None
    assert item(quantity=100, labels=["a", "b", "c"], rating=5, fragile=True).fragile is True
    assert item(rating=None).rating is None


@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("name", ""),
        ("name", "x" * 33),
        ("quantity", 0),
        ("quantity", 101),
        ("quantity", None),
        ("fragile", None),
        ("labels", []),
        ("labels", ["a", "b", "c", "d"]),
        ("rating", 6),
        ("attributes", {"a": "x", "b": "y"}),
        ("price", Decimal("0.00999999999999999999")),
    ],
)
def test_invalid_member_and_target_values(field: str, value: object) -> None:
    with pytest.raises(ValidationError) as error:
        item(**{field: value})
    assert error.value.errors()[0]["loc"] == (field,)


def test_nested_fractional_minimum() -> None:
    package = item().package.model_dump()
    with pytest.raises(ValidationError) as error:
        item(package={**package, "weightKg": 0.09})
    assert error.value.errors()[0]["loc"] == ("package", "weightKg")
