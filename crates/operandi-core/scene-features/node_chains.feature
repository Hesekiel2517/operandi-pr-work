# Modifiers feed each other through their own output, unwired inputs hold
# a fixed value, and Logic, Math Multi, Measure Distance, Random and Intersect exist.
check: crate::rigging::rig::has_node_chains
holds: rig nodes wired to each other, with fixed inputs, or of a newer kind
