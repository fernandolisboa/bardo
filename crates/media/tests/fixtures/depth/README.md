# Depth fixtures

The two pictures `tests/depth.rs` moves with depth, their depth maps and the
sheets of frames they must give (first, middle and last, side by side).

| Picture | Source | License |
| --- | --- | --- |
| `iceland.jpg` | NASA, satellite photograph | Public domain |
| `harvesters.jpg` | *The Harvesters*, Pieter Bruegel the Elder, The Metropolitan Museum of Art, Open Access | CC0 |

`BARDO_WRITE_GOLDEN=1 cargo test -p bardo-media --test depth` writes the
sheets again; look at them before you commit them.
