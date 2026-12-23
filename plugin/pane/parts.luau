-- The few pieces every screen is made of, on Tern's declarative view.

local kit = tern.kit
local parts = {
	-- The buttons of the latest pass, by key.
	buttons = {},
}

local function button(parent, key, tag_props)
	local node = kit.el(parent, key, "button", tag_props)
	parts.buttons[node.key] = true
	return node
end

function parts.el(parent, key, tag, class, text)
	return kit.el(parent, key, tag, { class = class, text = text })
end

-- A button that sends `event` with `value` to the host half.
function parts.button(parent, key, label, event, value, class)
	return button(parent, key, {
		class = "sg-btn " .. (class or ""),
		text = label,
		on = {
			click = function(ui, ev)
				ui.send(ev.key, event, value or "")
			end,
		},
	})
end

-- A button that stays in the pane.
function parts.act(parent, key, label, fn, class)
	return button(parent, key, {
		class = "sg-btn " .. (class or ""),
		text = label,
		on = { click = fn },
	})
end

-- A full-width row that is one button: a name, and what to know about it.
function parts.row(parent, key, label, note, event, value, class)
	local row = button(parent, key, {
		class = "sg-row " .. (class or ""),
		on = event and {
			click = function(ui)
				ui.send(key, event, value or "")
			end,
		},
		disabled = if event then nil else true,
	})
	parts.el(row, "label", "span", "sg-row-label", label)
	if note and note ~= "" then
		parts.el(row, "note", "span", "sg-row-note", note)
	end
	return row
end

function parts.heading(parent, text, class)
	return parts.el(parent, "title", "h1", "sg-h1 " .. (class or ""), text)
end

function parts.back(parent)
	return parts.button(parent, "back", "Back", "back", "", "sg-quiet")
end

-- What went wrong or what is going on, under a screen's title.
function parts.notes(parent, model)
	if model.busy then
		parts.el(parent, "busy", "p", "sg-busy", model.busy)
	end
	if model.bad then
		local box = kit.el(parent, "bad", "div", { class = "sg-bad", role = "alert" })
		local n = 0
		for line in model.bad:gmatch("[^\n]+") do
			n += 1
			parts.el(box, n, "p", "", line)
		end
	end
	if model.note then
		parts.el(parent, "said", "p", "sg-dim", model.note)
	end
end

-- 23159 as "23,159".
function parts.number(n)
	local out = tostring(n):reverse():gsub("(%d%d%d)", "%1,"):reverse()
	return (out:gsub("^,", ""))
end

return parts
