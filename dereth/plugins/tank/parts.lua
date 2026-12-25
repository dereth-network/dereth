-- The modules the engine is made of, by name. They call each other in circles (a fight walks, a
-- walk watches for a fight), which `require` cannot follow: each puts itself here as it loads, and
-- looks the others up here when it calls them.
return {}
