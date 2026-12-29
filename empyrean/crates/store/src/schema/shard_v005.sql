-- What the whole shard has done of a quest, who has claimed one that only the first may have, and
-- the events whose state outlives a restart. Names are in lower case.
CREATE TABLE server_quest (
    quest_Name TEXT NOT NULL PRIMARY KEY,
    num_Times_Completed INTEGER NOT NULL,
    last_Time_Completed INTEGER NOT NULL,
    layer TEXT NOT NULL
);
CREATE TABLE server_quest_claim (
    quest_Name TEXT NOT NULL,
    character_Id INTEGER NOT NULL,
    time INTEGER NOT NULL,
    PRIMARY KEY (quest_Name, character_Id)
);
CREATE TABLE server_event (
    event_Name TEXT NOT NULL PRIMARY KEY,
    state INTEGER NOT NULL,
    row_State INTEGER NOT NULL,
    layer TEXT NOT NULL,
    time INTEGER NOT NULL
);
