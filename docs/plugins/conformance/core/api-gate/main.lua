-- Declared for 1.0 on a host of 1.1, which takes os.clock's operation and both window capabilities
-- as 1.1's: what is newer than 1.0 is not there, as on a 1.0 host, unless the manifest lists its
-- capability.
print("os.clock", (pcall(os.clock)))
print("os.time", type(os.time()))
print("ui.window", host.has("ui.window"))
print("ui.hud", host.has("ui.hud"))
