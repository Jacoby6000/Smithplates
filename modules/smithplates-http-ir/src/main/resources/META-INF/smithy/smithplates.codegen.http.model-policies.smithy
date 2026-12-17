$version: "2.0"

namespace smithplates.codegen.http

/// Validation settings for one generated HTTP structure or union.
@trait(selector: ":is(structure, union)")
structure modelPolicy {
    /// Enable strict models, or set false to allow JSON scalar coercion on requests.
    strictTypes: Boolean

    /// Reject non-finite numbers.
    finiteNumbers: Boolean

    /// Handle unknown fields on the model and its request subclasses.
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
