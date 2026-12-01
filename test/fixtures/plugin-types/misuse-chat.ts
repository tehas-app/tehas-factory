// A chat takes messages and max tokens, and no tools.
import { model } from "tehas";

model.chat({ messages: [], maxTokens: 10, tools: [] }); // rejected: TS2353
