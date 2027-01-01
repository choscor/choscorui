local ui = require("@choscorui/ui")

return ui.Theme({
	colors = {
		background = { light = "#f6f7f9", dark = "#16181c" },
		foreground = { light = "#1c2024", dark = "#eceef1" },
		focus = { light = "#3b6fe0", dark = "#6d97f5" },
		card = { light = "#ffffff", dark = "#20232a" },
		line = { light = "#dcdfe4", dark = "#363b45" },
		muted = { light = "#667080", dark = "#9aa3b2" },
		accent = "#3b6fe0",
		danger = { light = "#c03434", dark = "#f08080" },
	},
	styles = {
		Button = {
			background = "card",
			borderColor = "line",
			borderWidth = 1,
			radius = 8,
			padding = { horizontal = 12, vertical = 7 },
			hover = { borderColor = "muted" },
			disabled = { opacity = 0.5 },
		},
		["Button.main"] = {
			background = "accent",
			foreground = "#ffffff",
			borderColor = "accent",
			hover = { opacity = 0.9 },
		},
		["Button.quiet"] = {
			background = "card",
			foreground = "muted",
			borderColor = "card",
			hover = { foreground = "danger" },
		},
		TextField = {
			background = "card",
			borderColor = "line",
			borderWidth = 1,
			radius = 8,
			padding = { horizontal = 10, vertical = 7 },
			parts = { placeholder = { foreground = "muted" } },
		},
	},
})
