//! A host can pass its projected AST directly and keep every file in memory.
use serde_json::json;
use smithplates::Generator;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let generator = Generator::new(
        &json!({
            "python":{"http":{"client": {"httpLibrary":"httpx"},
            "outputs":[{"sourceOutputDir":"src/generated","testOutputDir":"tests"}]}}
        }),
        ".",
    )?;
    let projection = json!({"smithy":"2.0","shapes":{
        "example#Catalog":{"type":"service","version":"1",
            "traits":{"smithplates.codegen.http#httpService":{}},
            "operations":[{"target":"example#Read"}]},
        "example#Read":{"type":"operation","traits":{
            "smithy.api#tags":["catalog"],
            "smithy.api#http":{"method":"GET","uri":"/item","code":200}},
            "output":{"target":"example#Item"}},
        "example#Item":{"type":"structure","members":{
            "title":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}}}
    }});
    let files = generator.generate_into(&projection, |result| {
        for warning in result.warnings {
            eprintln!("{warning}");
        }
        Ok::<_, String>(result.artifacts)
    })?;
    for path in files.keys() {
        println!("{}", path.display());
    }
    Ok(())
}
