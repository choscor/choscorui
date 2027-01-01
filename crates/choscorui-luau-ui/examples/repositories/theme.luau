local ui = require("@choscorui/ui")

return ui.Theme({
	colors = {
		background = "#f6f7f9",
		foreground = "#1c2024",
		focus = "#3b6fe0",
		card = "#ffffff",
		line = "#dcdfe4",
		muted = "#667080",
		accent = "#3b6fe0",
		danger = "#c03434",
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
