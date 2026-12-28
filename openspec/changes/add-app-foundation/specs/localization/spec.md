# Spec Delta

## Purpose

Lets people use the app in their own language and regional format, and makes new languages easy to contribute.

## ADDED Requirements

### Requirement: Choice of language
Everyone who uses the app SHALL be able to choose its language. Version 1 SHALL offer English and French.

#### Scenario: Switch to French
- **WHEN** a person chooses French
- **THEN** every text of the app is in French at once, and still is after reopening it on that device

#### Scenario: First visit
- **WHEN** someone opens the app for the first time
- **THEN** it uses the first supported language from their browser, or English when none matches

### Requirement: Regional formats
Dates, times, numbers and the first day of the week SHALL follow a regional format that people can choose separately from the language. Choosing a country SHALL set all of them at once, and each SHALL then be changeable on its own.

#### Scenario: English with French formats
- **GIVEN** a person who chose English with the format of France
- **WHEN** the app shows a date, a number and a week
- **THEN** the words are in English, the day comes before the month, 1000.5 is written "1 000,5" and weeks start on Monday

#### Scenario: English with United States formats
- **GIVEN** a person who chose English with the format of the United States
- **WHEN** the app shows a date, a number and a week
- **THEN** the month comes before the day, 1000.5 is written "1,000.5" and weeks start on Sunday

#### Scenario: One personal choice
- **GIVEN** a person with the format of Spain
- **WHEN** they choose weeks that start on Sunday
- **THEN** weeks start on Sunday, and dates, times and numbers stay as in Spain

#### Scenario: Another country after a personal choice
- **GIVEN** a person with the format of Spain and weeks that start on Sunday
- **WHEN** they choose the format of France
- **THEN** dates, times and numbers follow France, and weeks still start on Sunday

### Requirement: Correct plurals
Texts containing a count SHALL use the plural rules of the chosen language.

#### Scenario: Zero in French
- **WHEN** a French text shows the count 0
- **THEN** it uses the singular form

### Requirement: Complete translations
A release SHALL NOT contain a user-visible text that is missing in English or French. In any other language, a missing text SHALL appear in English until someone translates it.

#### Scenario: Forgotten French text
- **WHEN** a contribution adds an English text without the French one
- **THEN** the automated checks fail and name the missing text

#### Scenario: Text not yet translated by volunteers
- **GIVEN** Spanish, contributed by volunteers
- **WHEN** a contribution adds a text in English and French only
- **THEN** the automated checks pass and list the text as missing in Spanish
- **AND** people who use Spanish see that text in English, with the rest in Spanish

### Requirement: Languages added by translation file
A left-to-right language SHALL be addable by contributing a translation file, without changing program code.

#### Scenario: Spanish contribution
- **WHEN** a contributor adds a complete Spanish file
- **THEN** Spanish appears among the languages people can choose

### Requirement: Room for longer text
Screens SHALL stay usable when a text is 40% longer than its English version.

#### Scenario: Long labels on a phone
- **WHEN** the app runs with texts lengthened by 40% on a 360-pixel-wide screen
- **THEN** no text is cut off without a way to read it and no page scrolls sideways
