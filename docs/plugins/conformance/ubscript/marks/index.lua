-- UtilityBelt's marks in the world over the plugin interface's world markers: a D3D object anchored
-- on an object is a marker shown while it is visible, and 3-D text on an object is a text shape.
local acc = require("acclient")
local DRUDGE = 0x80000021

local arrow = acc.DecalD3D.NewD3DObj()
arrow.SetShape(acc.DecalD3DShape.VerticalArrow)
arrow.Color = 0xFFFF0000
arrow.Anchor(DRUDGE, 0.2, 0, 0, 0)
arrow.Visible = true
acc.DecalD3D.MarkObjectWith3DText(DRUDGE, "Here", "Arial", 0xFF00FF00)
print("marked")
