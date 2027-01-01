$version: "2.0"

namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#modelPolicy
use smithplates.codegen.http#omitUnset
use smithy.api#String
use smithy.api#http
use smithy.api#readonly
use smithy.api#required
use smithy.api#tags

@httpService
service Inventory {
    version: "1"
    operations: [Read]
}

@readonly
@tags(["items"])
@omitUnset
@http(method: "GET", uri: "/item", code: 200)
operation Read {
    output: Item
}

@modelPolicy(strictTypes: true)
structure Item {
    @required
    title: String
}
