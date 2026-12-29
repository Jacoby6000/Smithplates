$version: "2.0"
namespace paths

// Importing __path__.py replaces the package search path needed by paths.details.
structure __path__ { @required count: Integer }

// Only Archive reaches the ordinary filename model__path__.py.
structure Model__path__ { @required entry: __path__ }

@smithplates.codegen.http#httpService
service Archive { version: "1", operations: [GetPath, GetResult, GetEntry] }

@readonly @tags(["files"]) @http(method: "GET", uri: "/path")
operation GetPath { output: __path__ }

@readonly @tags(["files"]) @http(method: "GET", uri: "/result")
operation GetResult { output: paths.details#Result }

@readonly @tags(["files"]) @http(method: "GET", uri: "/entry")
operation GetEntry { output: Model__path__ }
