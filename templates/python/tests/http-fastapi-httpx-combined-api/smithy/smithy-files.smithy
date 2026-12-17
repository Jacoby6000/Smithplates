$version: "2.0"
namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#modelPolicy
use smithplates.codegen.http#httpProblem
use smithy.api#error
use smithy.api#http
use smithy.api#httpError
use smithy.api#httpPayload
use smithy.api#tags

@httpService
service WarehouseApi {
    version: "1"
    operations: [CreateShelfItem, AssignShelfSku, UpdateShelf, ChooseItem, SetCount,
                 SetPriority, _Validation, SlotPackages, RejectNullBody, SortPackages, InspectPackage, RequirePackage,
                 RecordPackage, SendPackage, PutItems]
    errors: [ServiceUnavailable]
}

structure BaseModel { @required count: Integer }
structure TypeAdapter { @required count: Integer }
structure Field { @required count: Integer }
structure Annotated { @required count: Integer }
structure Decimal { @required count: Integer }

@tags(["warehouse"])
@http(method: "POST", uri: "/items/{room}", code: 200)
operation PutItems {
    input := {
        @required @httpLabel room: Integer
        items: BaseModel
        adapter: TypeAdapter
        detail: Field
        note: Annotated
        number: Decimal
        price: Money = 1.25
    }
    output: ShelfSkuOutput
}

@tags(["warehouse"])
@http(method: "POST", uri: "/send/{room}", code: 200)
operation SendPackage {
    input := {
        @required @httpLabel room: Integer
        @httpQuery("cast") cast: String
        @httpQuery("mode") _cast: String
        @httpQuery("format") _body: String
        from: String
        _token: String
        _bodyAdapter: String
        field_from: String
    }
    output: ShelfSkuOutput
}

@tags(["warehouse"])
@http(method: "POST", uri: "/shelves/{shelfId}", code: 200)
operation UpdateShelf {
    input := {
        @required
        @httpLabel
        shelfId: String
        @required
        @jsonName("item-text")
        text: String
        itemCount: Quantity = 5
    }
    output: ShelfSkuOutput
}

apply UpdateShelfInput @modelPolicy(unknownFields: "forbid")

@range(min: 1)
long Size

@tags(["warehouse"])
@http(method: "POST", uri: "/counts/{room}", code: 200)
operation SetCount {
    input := {
        @required
        @httpLabel
        room: Integer
        @httpQuery("size")
        size: Size = 2
        @httpQuery("condition")
        @pattern("^new$")
        condition: Condition = "new"
        count: Integer = 5
    }
    output: ShelfSkuOutput
}

intEnum Priority {
    LOW = 1
    HIGH = 2
}

list Priorities {
    member: Priority
}

@tags(["warehouse"])
@http(method: "POST", uri: "/priority/{room}", code: 200)
operation SetPriority {
    input := {
        @required @httpLabel room: Integer = 1
        @required priority: Priority = 1
    }
    output: ShelfSkuOutput
}

@range(min: 0.1)
bigDecimal Money

@tags(["warehouse"])
@http(method: "POST", uri: "/record/{room}", code: 200)
operation RecordPackage {
    input := {
        @required @httpLabel room: Integer
        @httpQuery("price") price: Money = 1.25
        details: SelectionDetails
        @required count: Integer = 5
        active: Boolean = true
    }
    output: ShelfSkuOutput
}

apply RecordPackageInput @modelPolicy(unknownFields: "allow")

// Exercise collisions with the validation module and null-body dependency.
@tags(["warehouse"])
@http(method: "POST", uri: "/store/{room}", code: 200)
operation _Validation {
    input := {
        @required @httpLabel room: Integer
        @required packages: Packages
    }
    output: ShelfSkuOutput
}

@tags(["warehouse"])
@http(method: "POST", uri: "/name/{room}", code: 200)
operation RejectNullBody {
    input := {
        @required @httpLabel room: Integer
        named: PackageMap = {}
    }
    output: ShelfSkuOutput
}

@sparse
list PackageSlots {
    member: PackageDetails
}

@sparse
list Sizes {
    @range(min: 1)
    member: Integer
}

@tags(["warehouse"])
@http(method: "POST", uri: "/slots/{room}", code: 200)
operation SlotPackages {
    input := {
        @required @httpLabel room: Integer
        @httpQuery("sizes") sizes: Sizes
        slots: PackageSlots
    }
    output: ShelfSkuOutput
}

@tags(["warehouse"])
@http(method: "POST", uri: "/sort/{room}", code: 200)
operation SortPackages {
    input := {
        @required @httpLabel room: Integer
        packages: Packages
        named: PackageMap
        priority: Priority
        receipt: _InputPackageDetails
    }
    output: ShelfSkuOutput
}

@tags(["warehouse"])
@http(method: "POST", uri: "/inspect", code: 200)
operation InspectPackage {
    input := {
        @jsonName("source") @nestedProperties @httpPayload from: PackageDetails
    }
    output: ShelfSkuOutput
}

@tags(["warehouse"])
@http(method: "POST", uri: "/require", code: 200)
operation RequirePackage {
    input := {
        @jsonName("package-details") @required @nestedProperties @httpPayload class: PackageDetails
    }
    output: ShelfSkuOutput
}

@uniqueItems
@length(min: 1)
list Packages {
    member: PackageDetails
}

map PackageMap {
    key: String
    value: PackageDetails
}

@modelPolicy(unknownFields: "forbid")
union Selection {
    @jsonName("text")
    @length(min: 2)
    str: String
    receipt: _InputPackageDetails
    ordered: Packages
    named: PackageMap
    details: SelectionDetails
    level: SelectionLevel
    other: SelectionLevelShape
    levelShapeShape: String
}

structure SelectionLevelShape {
    @required x: Integer
}

structure SelectionDetails {
    @required
    rating: Integer
    child: SelectionDetails
    children: Selections
}

list Selections {
    member: SelectionDetails
}

intEnum SelectionLevel {
    OK = 1
}

@tags(["warehouse"])
@http(method: "POST", uri: "/choose", code: 200)
operation ChooseItem {
    input := {
        @required count: Integer = 5
        priority: Priority = 1
        @pattern("^(?=new)new$")
        condition: Condition = "new"
        priorities: Priorities
        packages: Packages
        byName: PackageMap
        selection: Selection
        receipt: _InputPackageDetails
    }
    output: ShelfSkuOutput
}

/// POST with @httpHeader, @httpLabel path labels, and a nested structure @httpPayload body.
@tags(["warehouse"])
@http(method: "POST", uri: "/warehouses/{warehouseId}/shelves/{shelfId}/items", code: 201)
operation CreateShelfItem {
    input: CreateShelfItemInput
    output: ShelfItemOutput
    errors: [Conflict, ServiceUnavailable]
}

/// POST with @httpHeader, one @httpLabel, and a primitive payload body member.
@tags(["warehouse"])
@http(method: "POST", uri: "/shelves/{shelfId}/skus", code: 201)
operation AssignShelfSku {
    input: AssignShelfSkuInput
    output: ShelfSkuOutput
}

@modelPolicy(strictTypes: false)
structure PackageDimensions {
    @required
    lengthCm: Integer

    @required
    widthCm: Integer

    @required
    heightCm: Integer
}

structure _InputPackageDetails {
    @required code: String
    from: String
}

@modelPolicy(unknownFields: "forbid")
structure PackageDetails {
    @required
    @range(min: 0.1)
    weightKg: Float

    @required
    dimensions: PackageDimensions

    weights: Weights
}

list Weights {
    @range(min: 0.01)
    member: BigDecimal
}

@length(min: 1, max: 3)
@uniqueItems
list Labels {
    member: Label
}

@pattern("^[a-z]+$")
string Label

@range(min: 1, max: 100)
integer Quantity

map Attributes {
    key: Label
    value: Quantity
}

@uniqueItems
list AttributeSets {
    member: Attributes
}

enum Condition {
    NEW = "new"
    USED = "used"
}

@modelPolicy(unknownFields: "forbid")
structure ItemDetails {
    @required
    @length(min: 1, max: 32)
    name: String

    @required
    package: PackageDetails

    labels: Labels
    quantity: Quantity = 1
    fragile: Boolean = false
    note: String = "Store \"upright\"\r\nKeep dry"
    @range(max: 5)
    rating: Integer
    @length(max: 1)
    attributes: Attributes = {}
    sets: AttributeSets = []
    condition: Condition
    @range(min: 0.01)
    price: BigDecimal = 0.01
}

structure CreateShelfItemInput {
    @httpHeader("X-Idempotency-Key")
    @length(min: 2)
    idempotencyKey: String

    @httpQuery("limit")
    @range(min: 1, max: 10)
    limit: Integer = 5

    @httpQuery("tag")
    tags: Labels

    @required
    @httpLabel
    @pattern("^w-[0-9]+$")
    warehouseId: String

    @required
    @httpLabel
    shelfId: String

    @httpPayload
    @required
    details: ItemDetails
}

structure AssignShelfSkuInput {
    @httpHeader("X-Request-Id")
    requestId: String

    @required
    @httpLabel
    shelfId: String

    @required
    @length(min: 2)
    sku: String
}

structure ShelfItemOutput {
    @httpHeader("X-Token")
    _token: String

    @httpHeader("X-Class")
    @jsonName("category")
    class: String

    field__token: String

    @required
    itemId: String

    @required
    name: String

    details: ItemDetails
}

structure ShelfSkuOutput {
    @required
    shelfId: String

    @required
    sku: String
}

@httpProblem(
    type: "https://example.com/errors/service-unavailable"
    title: "Service unavailable"
    code: 503
)
@error("server")
structure ServiceUnavailable {
    message: String
}

@httpError(409)
@error("client")
structure Conflict {
    message: String
}
