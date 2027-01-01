local native = ...

export type DateTime = {
	timestamp: number,
	zone: string,
	offset: number,
	year: number,
	month: number,
	day: number,
	hour: number,
	minute: number,
	second: number,
	millisecond: number,
	weekday: number,
	dayOfYear: number,
}

export type Parts = {
	year: number,
	month: number,
	day: number,
	hour: number?,
	minute: number?,
	second: number?,
	millisecond: number?,
}

export type Amount = {
	years: number?,
	months: number?,
	weeks: number?,
	days: number?,
	hours: number?,
	minutes: number?,
	seconds: number?,
	milliseconds: number?,
}

export type Unit = "year" | "month" | "week" | "day" | "hour" | "minute" | "second"

local datetime = {}

datetime.now = native.now :: (zone: string?) -> DateTime

datetime.fromTimestamp = native.fromTimestamp :: (seconds: number, zone: string?) -> DateTime

datetime.from = native.from :: (parts: Parts, zone: string?) -> DateTime

datetime.parse = native.parse :: (text: string, zone: string?) -> DateTime

datetime.format = native.format :: (moment: DateTime, pattern: string) -> string

datetime.toIso = native.toIso :: (moment: DateTime) -> string

datetime.add = native.add :: (moment: DateTime, amount: Amount) -> DateTime

datetime.startOf = native.startOf :: (moment: DateTime, unit: Unit) -> DateTime

datetime.count = native.count :: (from: DateTime, to: DateTime, unit: Unit) -> number

return table.freeze(datetime)
