# Python HTTP model policies

Use `@modelPolicy` on a structure or union to configure its generated Python client
and server models. Use `@explicitNull` on a member to require a key that
can hold `null`.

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

- `strictTypes: true` enables strict mode on the generated model. Omit it
  to keep strict JSON primitive and `intEnum` request checks while allowing
  conversion of wire strings to enum members. Set `strictTypes: false` to
  permit coercion of request scalars, including collection elements.
- `finiteNumbers: true` rejects NaN and positive or negative infinity in
  numeric fields.
- `unknownFields` accepts `"forbid"` (reject), `"ignore"` (drop), or
  `"allow"` (retain). The default is `"ignore"`. An extra matching a Python
  field name does not supply its wire alias. Signed clients omit the field
  unless supplied or edited. Request subclasses inherit the model's policy.
  For WebSocket member messages, annotate the input structure.
  Signed requests retain extra JSON numbers as numbers even when the same
  payload contains modeled `BigDecimal` fields.

When a REST operation also binds path, query or header values, a single body
member is unwrapped and uses its target model's unknown-field policy. For
multiple body members, annotate the input structure. `"allow"` accepts extra
keys, but the service receives only modeled arguments.

Settings apply to one shape. Annotate nested structures and unions separately.
Smithy [request constraints](http-plugin.md#python-request-validation) still
apply when coercion is enabled.

To migrate, remove `python.http.server.validation` from `smithy-build.json`.
Replace `strict: false` and `extra_fields: "forbid"` on affected models with:

```smithy
apply Measurement @modelPolicy(strictTypes: false, unknownFields: "forbid")
```

The model policy also applies to shared client and response models. If you
used only the old defaults (`strict: true`, `extra_fields: "ignore"`), remove
the block without adding traits.

`@explicitNull` works with or without `@required` and conflicts with
`@default`. It keeps the member's JSON alias and applies constraints to
non-null values. When dumping a model yourself, avoid `exclude_none=True`:
it drops required null keys along with optional nulls.
