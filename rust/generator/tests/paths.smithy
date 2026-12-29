$version: "2.0"
namespace paths

// Importing __path__.py replaces the package search path. Keep this model in its own package.
structure __path__ { @required count: Integer }
