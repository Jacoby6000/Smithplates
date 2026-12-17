import axios from "axios";
import { createApiClients } from "generated/example/recordsApi/client/clientRegistry";
import { testLongClient } from "../http-fetch-long-api/long-cases";

testLongClient(url => createApiClients(url, axios.create({
  adapter: "fetch",
  validateStatus: status => status === 200 || status === 409,
})));
