# Python HTTP model policies

Put a rule on a structure when both your Python client and server must
enforce it. For checks only on incoming FastAPI requests, use
[request constraints](http-plugin.md#python-request-validation) instead.

## Validate a structure on both sides

[Load the trait models](rust-run.md#run-with-java-smithy) and enable a
[Python HTTP target](configuration.md#http-settings). Make the structure
reachable from an operation, for example as its output, then regenerate.

**Fragment — Smithy model** in namespace `example`. Place the `use` lines
before your shapes.

```smithy
use smithplates.codegen.http#modelPolicy
use smithplates.codegen.http#explicitNull

@modelPolicy(strictTypes: true, finiteNumbers: true, unknownFields: "forbid")
structure Measurement {
    @required reading: Double
    @explicitNull unit: String
    note: String
}
```

Choose each setting independently. A policy applies only to this structure.
Annotate nested structures separately.

| Setting | Effect when Pydantic validates the model |
| --- | --- |
| `strictTypes: true` | Reject coercions such as `"2.5"` to `2.5`. Leave it off if you need Python strings converted to enum members. |
| `finiteNumbers: true` | Reject NaN and positive or negative infinity in numeric fields. |
| `unknownFields: "forbid"` | Reject keys the structure does not declare. Use `"ignore"` to drop them or `"allow"` to retain them. |

The generated request subclass inherits an explicit `unknownFields` choice.
Otherwise FastAPI requests use
[`python.http.server.validation.extra_fields`](configuration.md#http-settings).
Omitting a Boolean or setting it to `false` doesn't turn off other checks
such as strict JSON primitive validation on the server. In
[signed JSON](http/authentication.md#signed-request-payloads), retained extra
numbers stay numbers even alongside modeled `BigDecimal` fields.

## Require a key but permit null

Use `@explicitNull` on the structure member, with or without `@required`.
Don't combine it with `@default`. The key must appear under its wire name
(`@jsonName` if supplied). Constraints still apply to non-null values.

With the example above, put the parent of `generated/` on your import path
and run this check:

```python
from generated.example.measurement import Measurement
from pydantic import ValidationError

sample = Measurement.model_validate({"reading": 2.5, "unit": None})
assert sample.unit is None
assert sample.model_dump(mode="json", by_alias=True)["unit"] is None

try:
    Measurement.model_validate({"reading": 2.5})
except ValidationError as exc:
    assert exc.errors()[0]["loc"] == ("unit",)
else:
    raise AssertionError("accepted a missing unit")
```

The check exits silently. `note` can be absent, but an absent `unit`
fails even though `{"reading":2.5,"unit":null}` passes. A string reading
or an extra key also fails, even with `unit` present.

When serializing by hand, `exclude_none=True` drops **all** nulls,
including the required key. To omit only untouched fields in generated
client requests, see [JSON request presence](python-client-bindings.md#json-request-presence).
