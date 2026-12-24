-- Every screen but the match.

local board = require("board")
local camera = require("camera")
local parts = require("parts")
local kit = tern.kit
local el, button, row = parts.el, parts.button, parts.row

local pages = {}

-- What the player types stays in the pane until it is sent.
local draft = ""

local function empty(page, text)
	el(page, "empty", "p", "sg-dim", text)
end

function pages.menu(page, view, model)
	-- The name stands over this week's memory, before anybody has moved in.
	local wide = parts.width
	local sky = el(page, "sky", "div", "sg-sky")
	parts.words(sky, "title", "SEGFIGHT", nil, { tag = "h1", tall = math.clamp(wide / 11.9, 24, 92) })
	local high = if wide < 560 then 80 else 120
	local layout = board.layout(view.cells or 8000, wide, high)
	kit.el(sky, "city", "div", {
		class = `sg-y{high}`,
		["aria-hidden"] = "true",
		canvas = board.draw(layout, camera.city(layout), {}, {}, 0, 1),
	})
	pages.strip = {
		key = kit.el(page, "strip", "div", { class = "sg-strip sg-y40", ["aria-hidden"] = "true" }).key,
		text = table.concat({
			if view.week then view.week:match("^[^.]*") else "Two programs, one memory",
			"Greetings to Dewdney and Jones, who started this in 1984",
			"No memory cells were consulted",
			"Your agent could be in there right now",
			"Greetings to everybody who ever dereferenced null",
		}, "   /   "):upper(),
	}
	el(page, "tagline", "p", "", "You coach. Your agent writes the program. Two programs, one memory.")
	parts.notes(page, model)
	local list = el(page, "list", "div", "sg-list")
	for _, item in view.items do
		row(list, item.event, item.label, item.note, if item.off then nil else item.event, "", if item.off then "sg-off" else "")
	end
	if view.week then
		el(page, "week", "p", "sg-dim", view.week)
	end
	local foot = el(page, "foot", "div", "sg-bar")
	button(foot, "rules", "Rules", "rules")
	button(foot, "account", view.account, "account")
	button(foot, "calm", if model.calm then "Motion: calm" else "Motion: full", "calm")
	local update = view.update
	if update then
		button(foot, "updates", if update.by_hand then "Updates: by hand" else "Updates: automatic", "updates")
		if update.text then
			el(page, "update", "p", "sg-dim", update.text)
			local bar = el(page, "update_bar", "div", "sg-bar")
			if update.offer then
				button(bar, "update_now", "Update now", "update_now")
			end
			if update.offer or update.news then
				button(bar, "changes", "What changed", "changes")
			end
		end
	end
end

function pages.warriors(page, view, model)
	parts.heading(page, "My warriors")
	parts.notes(page, model)
	if #view.list > 0 then
		local list = el(page, "list", "div", "sg-list")
		for _, warrior in view.list do
			row(list, `w.{warrior.name}`, warrior.name, warrior.note, "warrior", warrior.name)
		end
	elseif not view.loading then
		empty(page, "A warrior is a small program with a folder of its own. Name one, and your agent writes it.")
	end
	local bar = el(page, "new", "div", "sg-bar")
	local function create(ui, ev)
		if draft ~= "" then
			ui.send(ev.key, "create", draft)
			draft = ""
		end
	end
	kit.el(bar, "name", "input", {
		class = "sg-input",
		placeholder = "Name of a new warrior",
		["aria-label"] = "Name of a new warrior",
		maxlength = "40",
		value = draft,
		on = {
			input = function(_, ev)
				draft = ev.value
			end,
			submit = create,
		},
	})
	parts.act(bar, "create", "New warrior", create, if #view.list == 0 then "sg-go" else "")
end

function pages.warrior(page, view, model)
	parts.heading(page, view.name, 1)
	if view.missing then
		empty(page, "Its folder is gone.")
		return
	end
	if view.strategy and view.strategy ~= "" then
		el(page, "strategy", "p", "", view.strategy)
	end
	if view.problems then
		local box = el(page, "problems", "div", "sg-bad")
		el(box, "title", "p", "", "It does not assemble yet:")
		for i, problem in view.problems do
			el(box, i, "p", "sg-mono", problem)
		end
	elseif view.length then
		el(page, "length", "p", "sg-dim", view.length)
	end
	parts.notes(page, model)
	local bar = el(page, "actions", "div", "sg-bar")
	button(bar, "agent", "Open my agent", "agent", view.name, "sg-go")
	button(bar, "source", "Open the code", "source", view.name)
	button(bar, "practise", "Practice match", "practise", view.name)

	parts.section(page, "ladders", "On the ladders")
	if #view.places > 0 then
		local list = el(page, "places", "div", "sg-list")
		for _, place in view.places do
			local note = if not place.fits
				then "breaks these rules"
				elseif place.note ~= "" then place.note
				else "submit"
			row(
				list,
				place.ladder,
				place.label,
				note,
				if place.fits then "enter" else nil,
				`{place.ladder} {view.name}`,
				if place.fits then "" else "sg-off"
			)
		end
	else
		empty(page, view.offline or "Looking up the ladders.")
	end
	kit.el(page, "dir", "p", { class = "sg-dim sg-mono", text = view.dir })
end

function pages.practice(page, view, model)
	parts.heading(page, "Practice match")
	if #view.warriors == 0 then
		empty(page, "You need a warrior first.")
		button(page, "warriors", "My warriors", "warriors", "", "sg-go")
		return
	end
	local bar = el(page, "setup", "div", "sg-bar")
	local function pick(event)
		return function(ui, id, ev)
			ui.send(ev.key, event, id)
		end
	end
	kit.select(bar, "with", { ["aria-label"] = "Warrior" }, view.warriors, view.warrior, pick("with"))
	el(bar, "under", "span", "sg-dim", "under")
	kit.select(bar, "rules", { ["aria-label"] = "Rules" }, view.rules, view.rule, pick("under"))
	if view.ready and not view.refused then
		button(bar, "fight", "Fight", "fight", "", "sg-go")
	end
	parts.notes(page, model)
	el(page, "facts", "p", "sg-dim", view.facts)
	if view.refused then
		el(page, "refused", "p", "sg-bad", view.refused)
	end
	parts.section(page, "against", if view.many then "Against any of these" else "Against")
	local list = el(page, "list", "div", "sg-list")
	for _, opponent in view.opponents do
		row(
			list,
			`{opponent.kind}.{opponent.name}`,
			opponent.name,
			if opponent.note ~= "" then opponent.note else opponent.kind,
			"against",
			opponent.name,
			if opponent.chosen then "sg-picked" else ""
		)
	end
	if #view.opponents == 0 then
		empty(page, "Nobody here may fight under these rules yet.")
	end
end

function pages.replays(page, view, model)
	parts.heading(page, "Replays")
	parts.notes(page, model)
	if #view.list == 0 then
		empty(page, if view.loading then "Looking." else "Matches you play are kept here.")
		return
	end
	local list = el(page, "list", "div", "sg-list")
	for _, replay in view.list do
		row(list, replay.id, `{replay.name} {replay.result}`, replay.note, "watch", replay.id)
	end
end

function pages.ladder(page, view, model)
	parts.heading(page, view.title)
	if view.facts then
		el(page, "facts", "p", "sg-dim", view.facts)
	end
	local tabs = el(page, "tabs", "div", "sg-bar")
	for _, tab in view.tabs do
		button(tabs, tab.id, tab.label, "ladder", tab.id, if tab.on then "sg-on" else "")
	end
	if #view.past > 0 then
		kit.select(tabs, "past", { ["aria-label"] = "Past weeks" }, view.past, view.season, function(ui, id, ev)
			ui.send(ev.key, "ladder", id)
		end, "Past weeks")
	end
	parts.notes(page, model)
	if #view.rows == 0 then
		if not model.bad then
			empty(page, if view.loading then "Fetching the standings." else "Nobody is here yet.")
		end
		return
	end
	local body = el(el(page, "table", "table", "sg-table"), "body", "tbody", "")
	local head = el(body, "head", "tr", "")
	el(head, "rank", "th", "", "#")
	el(head, "name", "th", "", "Warrior")
	el(head, "player", "th", "sg-wide", "Player")
	el(head, "rating", "th", "sg-n", "Rating")
	el(head, "record", "th", "sg-n", "W / L / T")
	for _, line in view.rows do
		local tr = kit.el(body, line.id, "tr", {
			class = if line.you then "sg-you" else "",
			["data-row"] = "1",
			tabindex = "0",
			on = {
				click = function(ui, ev)
					ui.send(ev.key, "entry", line.id)
				end,
				keydown = function(ui, ev)
					if ev.value == "Enter" then
						ui.send(ev.key, "entry", line.id)
					end
				end,
			},
		})
		el(tr, "rank", "td", "", line.rank)
		el(tr, "name", "td", "", line.name)
		el(tr, "player", "td", "sg-wide", line.player)
		el(tr, "rating", "td", "sg-n", line.rating)
		el(tr, "record", "td", "sg-n", line.record)
	end
	if view.range then
		local bar = el(page, "pages", "div", "sg-bar")
		if view.before then
			button(bar, "before", "Higher", "page", view.before)
		end
		el(bar, "range", "span", "sg-dim", view.range)
		if view.after then
			button(bar, "after", "Lower", "page", view.after)
		end
	end
end

function pages.entry(page, view, model)
	if view.loading or not view.name then
		parts.heading(page, "Warrior")
		parts.notes(page, model)
		return
	end
	parts.heading(page, view.name)
	el(page, "by", "p", "sg-dim", view.by)
	el(page, "place", "p", "", view.place)
	if view.strategy and view.strategy ~= "" then
		el(page, "strategy", "p", "", view.strategy)
	end
	parts.notes(page, model)
	if view.practise then
		button(el(page, "actions", "div", "sg-bar"), "rival", "Practise against it", "rival", "", "sg-go")
	end
	if #view.matches > 0 then
		parts.section(page, "recent", "Latest matches")
		local list = el(page, "matches", "div", "sg-list")
		for _, match in view.matches do
			row(list, match.id, match.result, match.note, "watch_match", match.id)
		end
	end
	parts.section(page, "code", "Its program")
	el(page, "source", "pre", "sg-source", view.source)
end

function pages.submit(page, view, model)
	parts.heading(page, `Submit {view.name}`)
	el(page, "to", "p", "", `It joins {view.ladder} and starts playing at once.{if view.ends then ` {view.ends}` else ""}`)
	if view.replaces then
		el(
			page,
			"replaces",
			"p",
			"",
			if view.replaces == view.name
				then "The version of it that is there now is replaced."
				else `{view.replaces} leaves this ladder: you have one warrior on each.`
		)
	end
	el(
		page,
		"license",
		"p",
		"sg-bad",
		"Submitting publishes the whole program, comments included, to everyone and for good, under the MIT licence. That is how people here learn from each other."
	)
	parts.notes(page, model)
	local bar = el(page, "actions", "div", "sg-bar")
	button(bar, "submit", if view.signed_in then "Publish and submit" else "Sign in to submit", "submit", "", "sg-go")
	button(bar, "no", "Not yet", "back")
end

function pages.account(page, view, model, tools)
	if view.player then
		parts.heading(page, view.player)
		local others = view.others or 0
		el(
			page,
			"state",
			"p",
			"sg-dim",
			if others == 0
				then "Signed in with GitHub."
				else `Signed in with GitHub, here and in {others} other {if others == 1 then "place" else "places"}.`
		)
		if view.message then
			el(page, "message", "p", "", view.message)
		end
		parts.notes(page, model)
		local bar = el(page, "actions", "div", "sg-bar")
		button(bar, "out", "Sign out", "sign_out")
		button(bar, "all", "Sign out everywhere", "sign_out_all")
		parts.act(bar, "delete", "Delete account", function(ui, ev)
			tools.confirm(ui, ev.key, {
				title = "Delete your account?",
				message = "Your GitHub name and id go. Your warriors stay on the ladder under \"deleted player\", with their programs as you published them. You can sign in again after 30 days; until then a scrambled form of your id is kept, so that nobody can leave and enter twice.",
				confirm = "Delete account",
				destructive = true,
				default = "cancel",
			}, "delete_account")
		end)
		return
	end
	parts.heading(page, "Sign in")
	if view.code then
		el(page, "how", "p", "", "Open GitHub and type this code. Segfight learns your GitHub name and id, and nothing else.")
		el(page, "code", "p", "sg-code", view.code)
		el(page, "url", "p", "sg-mono", view.url)
		el(page, "trust", "p", "sg-dim", "Only ever type a code you see here. One that somebody sends you would let them in as you.")
		local bar = el(page, "actions", "div", "sg-bar")
		button(bar, "open", "Open GitHub", "open_github", "", "sg-go")
		button(bar, "copy", "Copy the code", "copy_code")
		el(page, "left", "p", "sg-dim", `Waiting for GitHub. The code runs out in {view.left}.`)
		parts.notes(page, model)
		return
	end
	el(
		page,
		"why",
		"p",
		"",
		"Only the ladder needs it, so that everybody has one warrior in each. Practice works without."
	)
	if view.why then
		el(page, "ended", "p", "sg-bad", view.why)
	end
	parts.notes(page, model)
	if not model.busy then
		button(el(page, "actions", "div", "sg-bar"), "start", "Sign in with GitHub", "sign_in", "", "sg-go")
	end
end

function pages.rules(page, view, model)
	parts.heading(page, "Rules")
	el(
		page,
		"game",
		"p",
		"",
		"Warriors are small programs in Redcode that share one circular memory. Each turn, every warrior runs one instruction. Whoever has no process left is out. The last one running wins; if the turns run out first, it is a tie."
	)
	parts.notes(page, model)
	for i, rules in view.list do
		local box = el(page, i, "div", "")
		parts.section(box, "name", if rules.now then `{rules.name} (this week)` else rules.name)
		el(box, "summary", "p", "", rules.summary)
		el(box, "facts", "p", "sg-dim", rules.facts)
	end
end

return pages
