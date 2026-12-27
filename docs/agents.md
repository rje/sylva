# Sylva for AI agents

Sylva is made to be driven by a program: plants are text files, every command works without a window, pictures come back as files, and the same recipe, seed and
version always give the same plant. There are two ways in. Use the server if your agent speaks the Model Context Protocol, the command line if it has a shell.

## The server

`sylva mcp <folder>` talks MCP over stdin and stdout. It reads and writes only in that folder, starts no other program and uses no network.

For Claude Code:

    claude mcp add sylva -- /path/to/sylva mcp /path/to/my-plants

For agents that read their servers from JSON:

```json
{ "mcpServers": { "sylva": { "command": "/path/to/sylva", "args": ["mcp", "/path/to/my-plants"] } } }
```

| Tool | What it does |
|---|---|
| `list_species` | Lists the built-in species and the recipes in the folder |
| `read_recipe` | Returns a recipe's text. Its comments explain the fields |
| `new_recipe` | Makes a recipe from an existing one, with its own id and seed |
| `write_recipe` | Saves a recipe. Refuses an invalid one and says which line is wrong. Keeps the version before |
| `render` | Grows the plant and returns a picture |
| `compare` | Puts two pictures or recipes side by side and measures how much they differ |
| `check` | Looks for faults in the mesh or the detail levels |
| `export` | Writes USD, and glTF and compressed textures if asked |

Then ask for what you want: *"Make a downy oak, about 15 m tall and more open than the English oak. Show it to me in autumn, then export it for Unreal."*

## The command line

The loop is the same without the server:

    sylva list-species --json                                   # what there is
    sylva new downy_oak --from english_oak                      # writes downy_oak.toml
    sylva watch downy_oak.toml --once                           # draws downy_oak.png and stops
    sylva watch downy_oak.toml --once --view leaf_0.5m          # one view, larger
    sylva build downy_oak.toml --gltf --tex-res 2048            # writes out/downy_oak/

`watch` without `--once` runs until it is stopped. A mistake in the recipe is reported with its line and the names that are allowed there.
`manifest.json` in the export says everything a program needs to know about it; [the delivery contract](05-delivery-contract.md) explains it.

## What works well

1. **Look for the plant first.** There are 533, some under another name. A near relative is the best start.
2. **Choose by how it is built**, not by how it looks. Leaves, bark, colours and sizes are easy to change; the way it grows is not.
   [The map in the guide](guide.md#which-plant-to-start-from) says which plant to start from.
3. **Change one thing, then look at the picture.** Sizes first, then growth, leaves, colours, and flowers last. No number says whether a plant looks right.
4. **Mind `[individuals]`.** Its ranges win over the fields of the same name. This is the most common reason why a change does nothing.
5. **Compare with photographs**, from a distance and from close by.
6. **Look at more than one seed**: `sylva render --seeds downy_oak.toml`.

[The guide](guide.md) has all of this at length, and [the field reference](fields.md) lists every field with its default. For editors and validators there is a
[JSON Schema](recipe.schema.json).

## How far it can be trusted

An agent that was given only the guide made ten plants drawn at random. All ten passed the geometry check and were exported. That says that the steps work, not that the plants were beautiful:
let a person look before you ship one.
