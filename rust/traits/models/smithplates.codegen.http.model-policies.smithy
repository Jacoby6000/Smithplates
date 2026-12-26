$version: "2.0"

namespace smithplates.codegen.http

/// Validation settings for one generated HTTP structure.
@trait(selector: "structure")
structure modelPolicy {
    /// Use strict type validation instead of coercing input values.
    strictTypes: Boolean

    /// Reject non-finite numbers.
    finiteNumbers: Boolean

    /// Override unknown-field handling on the structure and its request subclasses.
    unknownFields: UnknownFieldPolicy
}

enum UnknownFieldPolicy {
    IGNORE = "ignore"
    ALLOW = "allow"
    FORBID = "forbid"
}

/// Require a key while permitting its value to be null.
@trait(selector: "structure > member", conflicts: [default])
structure explicitNull {}
