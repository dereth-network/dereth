-- From ACE (ACEmulator), AGPL-3.0: Database/Base/AuthenticationBase.sql, its tables without their comments.
-- The columns and types of ACE's database of accounts (`ace_auth`), which a dump is read against.

CREATE TABLE `accesslevel` (
  `level` int unsigned NOT NULL DEFAULT '0',
  `name` varchar(45) NOT NULL,
  `prefix` varchar(45) DEFAULT '',
  PRIMARY KEY (`level`),
  UNIQUE KEY `level` (`level`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE `account` (
  `accountId` int unsigned NOT NULL AUTO_INCREMENT,
  `accountName` varchar(50) NOT NULL,
  `passwordHash` varchar(88) NOT NULL,
  `passwordSalt` varchar(88) NOT NULL DEFAULT 'use bcrypt',
  `accessLevel` int unsigned NOT NULL DEFAULT '0',
  `email_Address` varchar(320) DEFAULT NULL,
  `create_Time` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `create_I_P` varbinary(16) DEFAULT NULL,
  `create_I_P_ntoa` varchar(45) GENERATED ALWAYS AS (inet6_ntoa(`create_I_P`)) VIRTUAL,
  `last_Login_Time` datetime DEFAULT NULL,
  `last_Login_I_P` varbinary(16) DEFAULT NULL,
  `last_Login_I_P_ntoa` varchar(45) GENERATED ALWAYS AS (inet6_ntoa(`last_Login_I_P`)) VIRTUAL,
  `total_Times_Logged_In` int unsigned NOT NULL DEFAULT '0',
  `banned_Time` datetime DEFAULT NULL,
  `banned_By_Account_Id` int unsigned DEFAULT NULL,
  `ban_Expire_Time` datetime DEFAULT NULL,
  `ban_Reason` varchar(1000) DEFAULT NULL,
  PRIMARY KEY (`accountId`),
  UNIQUE KEY `accountName_uidx` (`accountName`),
  KEY `accesslevel_idx` (`accessLevel`),
  CONSTRAINT `fk_accesslevel` FOREIGN KEY (`accessLevel`) REFERENCES `accesslevel` (`level`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
