import Lake
open Lake DSL

package «ChaftFormal» where
  srcDir := "."

@[default_target]
lean_lib «ChaftFormal» where
  roots := #[`ChaftFormal]
