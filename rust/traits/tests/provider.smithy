$version: "2.0"
namespace checks

@smithplates.codegen.http#modelPolicy(strictTypes: true, unknownFields: "forbid")
structure Policy {}

@smithplates.codegen.http#emptySuccess
operation Empty {}

// These nodes satisfy the IDL. Rust enforces the additional provider checks.
@smithplates.codegen.http#httpStaticHeader(name: "", value: "test")
structure Header {}

@error("client")
@smithplates.codegen.http#httpProblem(title: "")
structure Problem {}

@smithplates.codegen.sql#sqlDeriveSelect(from: {table: "petstore.db#Pet"}, projections: "id")
operation Query {}

@smithplates.codegen.sql#sqlManualMigration(
    version: 2
    tables: ["checks#Old"]
    sqlite: {up: "DROP TABLE old;"}
    postgres: {performed: "Dropped old after archiving rows."}
)
structure RetireOld {}
