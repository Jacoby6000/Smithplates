import { createApiClients } from "generated/example/recordsApi/client/clientRegistry";
import { testLongClient } from "./long-cases";

testLongClient(createApiClients);
