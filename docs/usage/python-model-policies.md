# Python HTTP model policies

Use `@modelPolicy` on a structure to configure its generated Python client
and server models. Use `@explicitNull` on a member to require a key that
can hold `null`. [Import the trait models](rust-run.md#run-with-java-smithy)
during assembly and enable a [Python HTTP target](http-plugin.md#configuration).

```smithy
$version: "2"
namespace example

use smithplates.codegen.http#modelPolicy
use smithplates.codegen.http#explicitNull

@modelPolicy(strictTypes: true, finiteNumbers: true, unknownFields: "forbid")
structure Measurement {
    @required
    reading: Double

    @explicitNull
    unit: String

    note: String
}
```

`{"reading": 2.5, "unit": null}` is valid. Omitting `unit`, passing `"2.5"`
as a string, or adding an unknown key fails validation. `note` may be omitted.

Each setting is independent:

- `strictTypes: true` enables Pydantic strict mode. For enum wire strings,
  leave this off if you need conversion from Python strings to enum members.
- `finiteNumbers: true` rejects NaN and positive or negative infinity in
  numeric fields.
- `unknownFields` accepts `"forbid"` (reject), `"ignore"` (drop), or
  `"allow"` (retain). A generated request subclass inherits the structure's
  explicit choice. Otherwise it uses `python.http.server.validation.extra_fields`.
  Signed requests retain extra JSON numbers as numbers even when the same
  payload contains modeled `BigDecimal` fields.

Settings apply to one structure. Annotate nested structures separately.
Omitted or false Boolean settings leave existing validation in place,
including [server request constraints](http-plugin.md).

`@explicitNull` works with or without `@required` and conflicts with
`@default`. It keeps the member's JSON alias and applies constraints to
non-null values. When dumping a model yourself, avoid `exclude_none=True`:
it drops required null keys along with optional nulls.
