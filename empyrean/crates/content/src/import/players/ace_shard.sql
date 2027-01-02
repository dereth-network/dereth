-- From ACE (ACEmulator), AGPL-3.0: Database/Base/ShardBase.sql, its tables without their comments.
-- The columns and types of ACE's database of players and their things (`ace_shard`), which a dump is read against.
-- With the one change its updates have made since: `motion` is unsigned (2021-10-08).

CREATE TABLE `biota` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `weenie_Class_Id` int unsigned NOT NULL,
  `weenie_Type` int NOT NULL DEFAULT '0',
  `populated_Collection_Flags` int unsigned NOT NULL DEFAULT '4294967295',
  PRIMARY KEY (`id`),
  KEY `biota_wcid_idx` (`weenie_Class_Id`),
  KEY `biota_type_idx` (`weenie_Type`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_allegiance` (
  `allegiance_Id` int unsigned NOT NULL,
  `character_Id` int unsigned NOT NULL,
  `banned` bit(1) NOT NULL,
  `approved_Vassal` bit(1) NOT NULL,
  PRIMARY KEY (`allegiance_Id`,`character_Id`),
  KEY `FK_allegiance_character_Id` (`character_Id`),
  CONSTRAINT `FK_allegiance_biota_Id` FOREIGN KEY (`allegiance_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE,
  CONSTRAINT `FK_allegiance_character_Id` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_anim_part` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `index` tinyint unsigned NOT NULL,
  `animation_Id` int unsigned NOT NULL,
  `order` tinyint unsigned DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `wcid_animpart_idx` (`object_Id`),
  CONSTRAINT `wcid_animpart` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_attribute` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `init_Level` int unsigned NOT NULL DEFAULT '0',
  `level_From_C_P` int unsigned NOT NULL DEFAULT '0',
  `c_P_Spent` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_attribute` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_attribute_2nd` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `init_Level` int unsigned NOT NULL DEFAULT '0',
  `level_From_C_P` int unsigned NOT NULL DEFAULT '0',
  `c_P_Spent` int unsigned NOT NULL DEFAULT '0',
  `current_Level` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_attribute2nd` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_body_part` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `key` smallint unsigned NOT NULL DEFAULT '0',
  `d_Type` int NOT NULL DEFAULT '0',
  `d_Val` int NOT NULL DEFAULT '0',
  `d_Var` float NOT NULL DEFAULT '0',
  `base_Armor` int NOT NULL DEFAULT '0',
  `armor_Vs_Slash` int NOT NULL DEFAULT '0',
  `armor_Vs_Pierce` int NOT NULL DEFAULT '0',
  `armor_Vs_Bludgeon` int NOT NULL DEFAULT '0',
  `armor_Vs_Cold` int NOT NULL DEFAULT '0',
  `armor_Vs_Fire` int NOT NULL DEFAULT '0',
  `armor_Vs_Acid` int NOT NULL DEFAULT '0',
  `armor_Vs_Electric` int NOT NULL DEFAULT '0',
  `armor_Vs_Nether` int NOT NULL DEFAULT '0',
  `b_h` int NOT NULL DEFAULT '0',
  `h_l_f` float NOT NULL DEFAULT '0',
  `m_l_f` float NOT NULL DEFAULT '0',
  `l_l_f` float NOT NULL DEFAULT '0',
  `h_r_f` float NOT NULL DEFAULT '0',
  `m_r_f` float NOT NULL DEFAULT '0',
  `l_r_f` float NOT NULL DEFAULT '0',
  `h_l_b` float NOT NULL DEFAULT '0',
  `m_l_b` float NOT NULL DEFAULT '0',
  `l_l_b` float NOT NULL DEFAULT '0',
  `h_r_b` float NOT NULL DEFAULT '0',
  `m_r_b` float NOT NULL DEFAULT '0',
  `l_r_b` float NOT NULL DEFAULT '0',
  PRIMARY KEY (`id`),
  UNIQUE KEY `wcid_bodypart_type_uidx` (`object_Id`,`key`),
  CONSTRAINT `wcid_bodypart` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_book` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `max_Num_Pages` int NOT NULL DEFAULT '0',
  `max_Num_Chars_Per_Page` int NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`),
  CONSTRAINT `wcid_bookdata` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_book_page_data` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `page_Id` int unsigned NOT NULL DEFAULT '0',
  `author_Id` int unsigned NOT NULL DEFAULT '0',
  `author_Name` varchar(255) NOT NULL DEFAULT '',
  `author_Account` varchar(255) NOT NULL DEFAULT 'prewritten',
  `ignore_Author` bit(1) NOT NULL,
  `page_Text` text NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `wcid_pageid_uidx` (`object_Id`,`page_Id`),
  CONSTRAINT `wcid_pagedata` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_bool` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `value` bit(1) NOT NULL,
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_bool` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_create_list` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `destination_Type` tinyint NOT NULL DEFAULT '0',
  `weenie_Class_Id` int unsigned NOT NULL DEFAULT '0',
  `stack_Size` int NOT NULL DEFAULT '0',
  `palette` tinyint NOT NULL DEFAULT '0',
  `shade` float NOT NULL DEFAULT '0',
  `try_To_Bond` bit(1) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `wcid_createlist` (`object_Id`),
  CONSTRAINT `wcid_createlist` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_d_i_d` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `value` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_did` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_emote` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `category` int unsigned NOT NULL DEFAULT '0',
  `probability` float NOT NULL DEFAULT '0',
  `weenie_Class_Id` int unsigned DEFAULT NULL,
  `style` int unsigned DEFAULT NULL,
  `substyle` int unsigned DEFAULT NULL,
  `quest` text,
  `vendor_Type` int DEFAULT NULL,
  `min_Health` float DEFAULT NULL,
  `max_Health` float DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `wcid_emote` (`object_Id`),
  CONSTRAINT `wcid_emote` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_emote_action` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `emote_Id` int unsigned NOT NULL DEFAULT '0',
  `order` int unsigned NOT NULL DEFAULT '0',
  `type` int unsigned NOT NULL DEFAULT '0',
  `delay` float NOT NULL DEFAULT '0',
  `extent` float NOT NULL DEFAULT '0',
  `motion` int unsigned DEFAULT NULL,
  `message` text,
  `test_String` text,
  `min` int DEFAULT NULL,
  `max` int DEFAULT NULL,
  `min_64` bigint DEFAULT NULL,
  `max_64` bigint DEFAULT NULL,
  `min_Dbl` double DEFAULT NULL,
  `max_Dbl` double DEFAULT NULL,
  `stat` int DEFAULT NULL,
  `display` bit(1) DEFAULT NULL,
  `amount` int DEFAULT NULL,
  `amount_64` bigint DEFAULT NULL,
  `hero_X_P_64` bigint DEFAULT NULL,
  `percent` double DEFAULT NULL,
  `spell_Id` int DEFAULT NULL,
  `wealth_Rating` int DEFAULT NULL,
  `treasure_Class` int DEFAULT NULL,
  `treasure_Type` int DEFAULT NULL,
  `p_Script` int DEFAULT NULL,
  `sound` int DEFAULT NULL,
  `destination_Type` tinyint DEFAULT NULL,
  `weenie_Class_Id` int unsigned DEFAULT NULL,
  `stack_Size` int DEFAULT NULL,
  `palette` int DEFAULT NULL,
  `shade` float DEFAULT NULL,
  `try_To_Bond` bit(1) DEFAULT NULL,
  `obj_Cell_Id` int unsigned DEFAULT NULL,
  `origin_X` float DEFAULT NULL,
  `origin_Y` float DEFAULT NULL,
  `origin_Z` float DEFAULT NULL,
  `angles_W` float DEFAULT NULL,
  `angles_X` float DEFAULT NULL,
  `angles_Y` float DEFAULT NULL,
  `angles_Z` float DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `wcid_category_set_order_uidx` (`emote_Id`,`order`),
  CONSTRAINT `emoteid_emoteaction` FOREIGN KEY (`emote_Id`) REFERENCES `biota_properties_emote` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_enchantment_registry` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `enchantment_Category` int unsigned NOT NULL DEFAULT '0',
  `spell_Id` int NOT NULL DEFAULT '0',
  `layer_Id` smallint unsigned NOT NULL DEFAULT '0',
  `has_Spell_Set_Id` bit(1) NOT NULL,
  `spell_Category` smallint unsigned NOT NULL DEFAULT '0',
  `power_Level` int unsigned NOT NULL DEFAULT '0',
  `start_Time` double NOT NULL DEFAULT '0',
  `duration` double NOT NULL DEFAULT '0',
  `caster_Object_Id` int unsigned NOT NULL DEFAULT '0',
  `degrade_Modifier` float NOT NULL DEFAULT '0',
  `degrade_Limit` float NOT NULL DEFAULT '0',
  `last_Time_Degraded` double NOT NULL DEFAULT '0',
  `stat_Mod_Type` int unsigned NOT NULL DEFAULT '0',
  `stat_Mod_Key` int unsigned NOT NULL DEFAULT '0',
  `stat_Mod_Value` float NOT NULL DEFAULT '0',
  `spell_Set_Id` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`spell_Id`,`caster_Object_Id`,`layer_Id`),
  UNIQUE KEY `wcid_enchantmentregistry_objectId_spellId_layerId_uidx` (`object_Id`,`spell_Id`,`layer_Id`),
  CONSTRAINT `wcid_enchantmentregistry` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_event_filter` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `event` int NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`event`),
  CONSTRAINT `wcid_eventfilter` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_float` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `value` double NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_float` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_generator` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `probability` float NOT NULL DEFAULT '0',
  `weenie_Class_Id` int unsigned NOT NULL DEFAULT '0',
  `delay` float DEFAULT '0',
  `init_Create` int NOT NULL DEFAULT '0',
  `max_Create` int NOT NULL DEFAULT '0',
  `when_Create` int unsigned NOT NULL DEFAULT '0',
  `where_Create` int unsigned NOT NULL DEFAULT '0',
  `stack_Size` int DEFAULT NULL,
  `palette_Id` int unsigned DEFAULT NULL,
  `shade` float DEFAULT NULL,
  `obj_Cell_Id` int unsigned DEFAULT NULL,
  `origin_X` float DEFAULT NULL,
  `origin_Y` float DEFAULT NULL,
  `origin_Z` float DEFAULT NULL,
  `angles_W` float DEFAULT NULL,
  `angles_X` float DEFAULT NULL,
  `angles_Y` float DEFAULT NULL,
  `angles_Z` float DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `wcid_generator` (`object_Id`),
  CONSTRAINT `wcid_generator` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_i_i_d` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `value` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  KEY `type_value_idx` (`type`,`value`),
  CONSTRAINT `wcid_iid` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_int` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `value` int NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_int` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_int64` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `value` bigint NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_int64` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_palette` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `sub_Palette_Id` int unsigned NOT NULL,
  `offset` smallint unsigned NOT NULL,
  `length` smallint unsigned NOT NULL,
  `order` tinyint unsigned DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `wcid_palette_idx` (`object_Id`),
  CONSTRAINT `wcid_palette` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_position` (
  `object_Id` int unsigned NOT NULL,
  `position_Type` smallint unsigned NOT NULL,
  `obj_Cell_Id` int unsigned NOT NULL,
  `origin_X` float NOT NULL,
  `origin_Y` float NOT NULL,
  `origin_Z` float NOT NULL,
  `angles_W` float NOT NULL,
  `angles_X` float NOT NULL,
  `angles_Y` float NOT NULL,
  `angles_Z` float NOT NULL,
  PRIMARY KEY (`object_Id`,`position_Type`),
  KEY `type_cell_idx` (`position_Type`,`obj_Cell_Id`),
  CONSTRAINT `wcid_position` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_skill` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `level_From_P_P` smallint unsigned NOT NULL DEFAULT '0',
  `s_a_c` int unsigned NOT NULL DEFAULT '0',
  `p_p` int unsigned NOT NULL DEFAULT '0',
  `init_Level` int unsigned NOT NULL DEFAULT '0',
  `resistance_At_Last_Check` int unsigned NOT NULL DEFAULT '0',
  `last_Used_Time` double NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_skill` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_spell_book` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `spell` int NOT NULL DEFAULT '0',
  `probability` float NOT NULL DEFAULT '0',
  PRIMARY KEY (`object_Id`,`spell`),
  CONSTRAINT `wcid_spellbook` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_string` (
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `type` smallint unsigned NOT NULL DEFAULT '0',
  `value` text NOT NULL,
  PRIMARY KEY (`object_Id`,`type`),
  CONSTRAINT `wcid_string` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `biota_properties_texture_map` (
  `id` int unsigned NOT NULL AUTO_INCREMENT,
  `object_Id` int unsigned NOT NULL DEFAULT '0',
  `index` tinyint unsigned NOT NULL,
  `old_Id` int unsigned NOT NULL,
  `new_Id` int unsigned NOT NULL,
  `order` tinyint unsigned DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `wcid_texturemap_idx` (`object_Id`),
  CONSTRAINT `wcid_texturemap` FOREIGN KEY (`object_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character` (
  `id` int unsigned NOT NULL,
  `account_Id` int unsigned NOT NULL DEFAULT '0',
  `name` varchar(255) NOT NULL,
  `is_Plussed` bit(1) NOT NULL,
  `is_Deleted` bit(1) NOT NULL,
  `delete_Time` bigint unsigned NOT NULL DEFAULT '0',
  `last_Login_Timestamp` double NOT NULL DEFAULT '0',
  `total_Logins` int NOT NULL DEFAULT '0',
  `character_Options_1` int NOT NULL DEFAULT '0',
  `character_Options_2` int NOT NULL DEFAULT '0',
  `gameplay_Options` blob,
  `spellbook_Filters` int unsigned NOT NULL DEFAULT '16383',
  `hair_Texture` int unsigned NOT NULL DEFAULT '0',
  `default_Hair_Texture` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`id`),
  KEY `character_account_idx` (`account_Id`),
  KEY `character_name_idx` (`name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_contract_registry` (
  `character_Id` int unsigned NOT NULL DEFAULT '0',
  `contract_Id` int unsigned NOT NULL,
  `delete_Contract` bit(1) NOT NULL,
  `set_As_Display_Contract` bit(1) NOT NULL,
  PRIMARY KEY (`character_Id`,`contract_Id`),
  CONSTRAINT `wcid_contract` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_fill_comp_book` (
  `character_Id` int unsigned NOT NULL DEFAULT '0',
  `spell_Component_Id` int NOT NULL DEFAULT '0',
  `quantity_To_Rebuy` int NOT NULL DEFAULT '0',
  PRIMARY KEY (`character_Id`,`spell_Component_Id`),
  CONSTRAINT `wcid_fillcompbook` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_friend_list` (
  `character_Id` int unsigned NOT NULL DEFAULT '0',
  `friend_Id` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`character_Id`,`friend_Id`),
  CONSTRAINT `wcid_friend` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_quest_registry` (
  `character_Id` int unsigned NOT NULL DEFAULT '0',
  `quest_Name` varchar(255) NOT NULL,
  `last_Time_Completed` int unsigned NOT NULL DEFAULT '0',
  `num_Times_Completed` int NOT NULL DEFAULT '0',
  PRIMARY KEY (`character_Id`,`quest_Name`),
  CONSTRAINT `wcid_questbook` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_shortcut_bar` (
  `character_Id` int unsigned NOT NULL DEFAULT '0',
  `shortcut_Bar_Index` int unsigned NOT NULL DEFAULT '0',
  `shortcut_Object_Id` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`character_Id`,`shortcut_Bar_Index`),
  KEY `wcid_shortcutbar_idx` (`character_Id`),
  CONSTRAINT `wcid_shortcutbar` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_spell_bar` (
  `character_Id` int unsigned NOT NULL DEFAULT '0',
  `spell_Bar_Number` int unsigned NOT NULL DEFAULT '0',
  `spell_Bar_Index` int unsigned NOT NULL DEFAULT '0',
  `spell_Id` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`character_Id`,`spell_Bar_Number`,`spell_Id`),
  KEY `spellBar_idx` (`spell_Bar_Index`),
  CONSTRAINT `characterId_spellbar` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_squelch` (
  `character_Id` int unsigned NOT NULL,
  `squelch_Character_Id` int unsigned NOT NULL,
  `squelch_Account_Id` int unsigned NOT NULL,
  `type` int unsigned NOT NULL,
  PRIMARY KEY (`character_Id`,`squelch_Character_Id`),
  CONSTRAINT `squelch_character_Id_constraint` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `character_properties_title_book` (
  `character_Id` int unsigned NOT NULL DEFAULT '0',
  `title_Id` int unsigned NOT NULL DEFAULT '0',
  PRIMARY KEY (`character_Id`,`title_Id`),
  CONSTRAINT `wcid_titlebook` FOREIGN KEY (`character_Id`) REFERENCES `character` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `config_properties_boolean` (
  `key` varchar(255) NOT NULL,
  `value` bit(1) NOT NULL,
  `description` text,
  PRIMARY KEY (`key`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `config_properties_double` (
  `key` varchar(255) NOT NULL,
  `value` double NOT NULL,
  `description` text,
  PRIMARY KEY (`key`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `config_properties_long` (
  `key` varchar(255) NOT NULL,
  `value` bigint NOT NULL,
  `description` text,
  PRIMARY KEY (`key`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `config_properties_string` (
  `key` varchar(255) NOT NULL,
  `value` text NOT NULL,
  `description` text,
  PRIMARY KEY (`key`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `house_permission` (
  `house_Id` int unsigned NOT NULL,
  `player_Guid` int unsigned NOT NULL,
  `storage` bit(1) NOT NULL,
  PRIMARY KEY (`house_Id`,`player_Guid`),
  KEY `biota_Id_house_Id_idx` (`house_Id`),
  CONSTRAINT `biota_Id_house_Id` FOREIGN KEY (`house_Id`) REFERENCES `biota` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
