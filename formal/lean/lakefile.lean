import Lake
open Lake DSL

package «ChaftFormal» where
  srcDir := "."

@[default_target]
lean_lib «ChaftFormal» where
  roots := #[`ChaftFormal]

lean_exe «chaft-oracle» where
  root := `Oracle.Main
  moreLinkArgs := if System.Platform.isOSX then #["-Wl,-no_data_const"] else #[]
