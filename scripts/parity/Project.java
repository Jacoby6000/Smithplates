import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.List;
import software.amazon.smithy.model.Model;
import software.amazon.smithy.model.node.Node;
import software.amazon.smithy.model.shapes.ModelSerializer;

/** Assemble the source projection used by SmithyBuildTemplateRunner. Test fixtures only. */
class Project {
    public static void main(String[] args) throws IOException {
        var inputs = List.of(args);
        int separator = inputs.indexOf("--");
        var traits = inputs.subList(0, separator);
        var serializer = ModelSerializer.builder().build();
        for (String source : inputs.subList(separator + 1, inputs.size())) {
            Path fixture = Path.of(source).getParent();
            Path output = Path.of("rust/target/fixtures").resolve(fixture.getName(1)).resolve(fixture.getFileName());
            var config = Node.parse(Files.readString(fixture.resolve("smithy-build.json"))).expectObjectNode();
            Node.assertEquals(config.expectArrayMember("sources"), Node.fromStrings("smithy"));
            var settings = config.expectObjectMember("plugins").expectObjectMember("smithplates");

            // The Scala fixture runner permits primitive SQL results and WebSocket union bindings.
            var assembler = Model.assembler().disableValidation();
            traits.forEach(assembler::addImport);
            var model = assembler.addImport(source).assemble().unwrap();
            Files.createDirectories(output);
            write(output, "model.json", serializer.serialize(model));
            write(output, "settings.json", settings);
        }
    }

    static void write(Path directory, String name, Node node) throws IOException {
        Path temp = Files.createTempFile(directory, name, ".tmp");
        Files.writeString(temp, Node.prettyPrintJson(node) + "\n");
        Files.move(temp, directory.resolve(name), StandardCopyOption.ATOMIC_MOVE);
    }
}
