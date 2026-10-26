# Interpolation boundaries

Equivalent external and escaped inline templates cover Unicode, quoted closing delimiters,
object nesting, plain-attribute comparisons, literal block words beside real control flow,
local/member collisions, and damaged-string recovery. Each damaged interpolation gives one
unparsed-expression diagnostic; the later member retains its original physical source line.
The inline literal encodes newlines so all its evidence belongs to its one physical source line.
