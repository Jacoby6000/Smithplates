$version: "2.0"

namespace smithplates.codegen.http

/// Decode the entire JSON response into this member of the output structure.
@trait(
    selector: "structure > member"
    structurallyExclusive: "member"
    conflicts: [httpPayload, httpHeader]
)
structure jsonRoot {}

/// Send the required blob payload as one file part. The value names a
/// required string sibling carrying the filename.
@trait(selector: "structure > member[trait|httpPayload][trait|required]", conflicts: [signedBy])
@length(min: 1)
string multipartFile

/// Accept an empty HTTP 204 in addition to the modeled successful response.
@trait(selector: "operation")
structure emptySuccess {}

/// Omit unset fields, including modeled defaults, from JSON request bodies.
@trait(selector: "operation")
structure omitUnset {}
