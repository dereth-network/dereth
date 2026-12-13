-- Declared for draft 0.2 on a host still on a draft, which takes os.clock's operation and the
-- window capability as a later version's: before 1.0 nothing is held back.
print("os.clock", (pcall(os.clock)))
print("ui.window", host.has("ui.window"))
