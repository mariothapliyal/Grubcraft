# The packs' configs

What `gc_artbake --config X.ron --shared SRC --out X.pak` baked each art file of
the new look from ([docs/52](../../docs/52-model-deliveries.md)). The models
themselves are not in git. `heads-brood` (the Brood's bridge heads) has no config here: its
one was lost, so write it like `heads-choir.ron` before baking that pack again.

A model stays in the pack it is in: moving it changes two files that every
player then downloads again.
