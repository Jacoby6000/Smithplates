import json
from uuid import UUID

import pytest
from generated.example.models import record_repository_models as models
from pydantic import TypeAdapter


@pytest.mark.integration
@pytest.mark.sqlite
@pytest.mark.postgres
@pytest.mark.filterwarnings("error")
def test_structured_union_members_in_json_columns() -> None:
    decoded = json.loads('{"branch":{"count":42}}')
    choice = models.validate_choice(decoded)
    assert isinstance(choice, models.ChoiceBranch)
    assert choice.branch == models.Branch(count=42)
    singleton = models.validate_singleton_choice({"leaf": {"text": "one"}})
    assert singleton == models.SingletonChoiceLeaf(models.Leaf("one"))
    row = models.Record(UUID(int=1), {}, [choice], [singleton], None)
    dumped = TypeAdapter(models.Record).dump_python(row, mode="json")
    assert dumped["id"] == str(row.id)
    assert dumped["choices"] == [decoded]
    assert dumped["singleton_choices"] == [{"leaf": {"text": "one"}}]
