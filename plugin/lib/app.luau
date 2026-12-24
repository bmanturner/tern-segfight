--!strict
-- Decides everything the panes show. Makes no `tern` calls: what it needs from outside is handed to
-- `new`, so `luau test/run.luau` covers it.

local words = require("./words")

local app = {}

export type Outside = {
	-- Runs the helper; answers its JSON, or its message when it failed.
	helper: (args: { string }, stdin: string?, done: (ok: boolean, answer: any) -> ()) -> (),
	-- Asks the ladder's server; status 0 means it could not be reached.
	-- `text` is the answer as it came.
	ask: (
		method: string,
		path: string,
		token: string?,
		body: any?,
		done: (status: number, answer: any, text: string) -> ()
	) -> (),
	after: (ms: number, fn: () -> ()) -> (),
	-- Whether the pane is still open.
	watched: (pane: Pane) -> boolean,
	now: () -> number, -- Unix seconds
	encode: (value: any) -> string,
	render: () -> (),
	-- Keeps this copy up to date (lib/update); nil for a copy that cannot be.
	updates: () -> any,
	-- `ticket` is a random word nobody else can know; see host.luau.
	open_agent: (ticket: string, dir: string, say: string?) -> (),
	open: (what: string) -> (),
	browse: (url: string) -> (),
	copy: (text: string) -> (),
	remember: (key: string, value: any) -> (),
	recall: (key: string) -> any,
}

-- One pane.
export type Pane = {
	screen: string,
	-- The screens to go back to.
	trail: { any },
	-- What this screen is about: a warrior's name, a season, a match.
	about: any,
	film: any?,
	note: string?,
	bad: string?,
	busy: string?,
	-- Raised when the pane moves on, so that late answers can tell.
	visit: number,
	-- In the pane's own units; the drawing only needs to hear that it changed.
	size: string?,
}

local PAGE = 50
-- How long answers of the ladder stay fresh, in seconds.
local FRESH = 30
-- Between two looks at standings that are still moving, in milliseconds.
local BUSY = 3000
-- Never taken from the server: whoever controlled that could send players to a page of their own.
local GITHUB = "https://github.com/login/device"
local OFFLINE = "The ladder cannot be reached. Practice works without it."
local LADDERS = {
	{ id = "weekly", label = "This week" },
	{ id = "classic", label = "Classic" },
	{ id = "experimental", label = "Experimental" },
}

local function find(list: { any }?, key: string, value: any): any?
	for _, item in list or {} do
		if item[key] == value then
			return item
		end
	end
	return nil
end

local function has(list: { any }?, value: any): boolean
	return table.find(list or {}, value) ~= nil
end

function app.new(out: Outside)
	-- Shared by all panes.
	local home: any = nil -- the player's folder, as the helper reports it
	local home_bad: string? = nil
	local token: string? = nil
	local me: any = nil
	local ladders: any = nil
	local ladders_at = -math.huge
	local ladders_bad: string? = nil
	local seasons: { [string]: any } = {} -- standings by season and page
	local flow: any = nil -- a sign-in under way
	local calm = out.recall("calm") == true
	local camera = out.recall("camera") or "city" -- the view of a match

	local self = {}

	local function go(pane: Pane, screen: string, about: any?, replace: boolean?)
		if not replace then
			table.insert(pane.trail, { screen = pane.screen, about = pane.about, film = pane.film })
			if #pane.trail > 20 then
				table.remove(pane.trail, 1)
			end
		end
		pane.screen, pane.about = screen, about or {}
		pane.film, pane.note, pane.bad, pane.busy = nil, nil, nil, nil
		pane.visit += 1
	end

	-- Says what the pane waits for, and runs `done` only if the pane is still there when it comes.
	local function waiting<A...>(pane: Pane, busy: string, done: (A...) -> ()): (A...) -> ()
		pane.busy, pane.bad, pane.note = busy, nil, nil
		local visit = pane.visit
		return function(...: A...)
			if pane.visit == visit then
				pane.busy = nil
				done(...)
			end
			out.render()
		end
	end

	-- The message of a failed answer.
	local function complaint(status: number, answer: any): string
		if status == 0 then
			return OFFLINE
		end
		local why = type(answer) == "table" and answer.error
		return if type(why) == "table" and type(why.message) == "string"
			then why.message
			else `The ladder answered something unexpected ({status}). Try again later.`
	end

	local function forget_me()
		token, me = nil, nil
		out.helper({ "token", "clear" }, nil, function() end)
	end

	local function load_home(done: (() -> ())?)
		out.helper({ "state" }, nil, function(ok, answer)
			if ok then
				home, home_bad = answer, nil
			else
				home_bad = answer
			end
			if done then
				done()
			end
			out.render()
		end)
	end

	local function load_me()
		if not token then
			return
		end
		out.ask("GET", "/v1/me", token, nil, function(status, answer)
			if status == 200 then
				me = answer
			elseif status == 401 then
				-- Signed out elsewhere, or the account is gone.
				forget_me()
			end
			out.render()
		end)
	end

	local function load_ladders(force: boolean?)
		if not force and out.now() - ladders_at < FRESH then
			return
		end
		ladders_at = out.now()
		out.ask("GET", "/v1/ladders", nil, nil, function(status, answer)
			if status == 200 then
				ladders, ladders_bad = answer, nil
				-- The agent and `--rules` need this week's rules too.
				for _, season in answer.ladders do
					if home and not find(home.rules, "id", season.rules.id) then
						out.helper({ "rules" }, out.encode(season.rules), function() end)
					end
				end
			else
				ladders_bad = complaint(status, answer)
				ladders_at = -math.huge
			end
			out.render()
		end)
	end

	local function season_of(id: string): any?
		if not ladders then
			return nil
		end
		return find(ladders.ladders, "ladder", id)
			or find(ladders.ladders, "id", id)
			or find(ladders.past_weeks, "id", id)
	end

	local load_season: (pane: Pane, force: boolean?) -> ()
	function load_season(pane, force)
		local id, offset = pane.about.season, pane.about.offset or 0
		local key = `{id}/{offset}`
		local held = seasons[key]
		if held and not force and out.now() - held.at < FRESH then
			return
		end
		out.ask(
			"GET",
			`/v1/seasons/{id}/standings?limit={PAGE}&offset={offset}`,
			nil,
			nil,
			function(status, answer)
				local here = pane.screen == "ladder" and pane.about.season == id
				if status == 200 then
					answer.at = out.now()
					seasons[key] = answer
					if here then
						pane.bad = nil
					end
					-- New warriors are still playing: look again soon, as long as somebody watches.
					local visit = pane.visit
					for _, row in answer.standings do
						if here and row.to_play > 0 then
							out.after(BUSY, function()
								if pane.visit == visit and out.watched(pane) then
									load_season(pane, true)
								end
							end)
							break
						end
					end
				elseif here then
					pane.bad = complaint(status, answer)
				end
				out.render()
			end
		)
	end

	local function mine(name: string): any?
		return if home then find(home.warriors, "name", name) else nil
	end

	-- Which fighter of a film the player is, counted from 1.
	local function my_side(film: any): number
		for i, star in film.fighters do
			if star.player and me and star.player == me.player.name then
				return i
			end
		end
		for i, star in film.fighters do
			if not star.player and mine(star.name) then
				return i
			end
		end
		return 1
	end

	local function show_film(pane: Pane, film: any, about: any)
		about.side = my_side(film)
		go(pane, "match", about, pane.screen == "match")
		pane.film = film
	end

	local function watch(pane: Pane, id: string, score: any?)
		out.helper(
			{ "film", id },
			nil,
			waiting(pane, "Setting up the match.", function(ok, film)
				if ok then
					show_film(pane, film, { id = id, score = score })
				else
					pane.bad = film
				end
			end)
		)
	end

	-- What practice needs before it can start.
	local function rules_by_id(id: string): any?
		local known = home and find(home.rules, "id", id)
		if known then
			return known
		end
		for _, season in if ladders then ladders.ladders else {} do
			if season.rules.id == id then
				return season.rules
			end
		end
		return nil
	end

	local function opponents(about: any): { any }
		local found = {}
		local function add(list: { any }, kind: string)
			for _, warrior in list do
				if warrior.name ~= about.warrior and has(warrior.fits, about.rules) then
					table.insert(found, { name = warrior.name, kind = kind, note = warrior.strategy or "" })
				end
			end
		end
		if home then
			add(home.practice, "practice")
			add(home.rivals or {}, "from the ladder")
			add(home.warriors, "yours")
		end
		return found
	end

	-- Drops chosen opponents that the chosen rules do not allow.
	local function tidy_practice(about: any)
		local allowed = opponents(about)
		local rules = rules_by_id(about.rules)
		local most = if rules then rules.fighters - 1 else 1
		local kept = {}
		for _, name in about.chosen do
			if #kept < most and find(allowed, "name", name) then
				table.insert(kept, name)
			end
		end
		about.chosen = kept
	end

	local function practise(pane: Pane, warrior: string?, rules: string?, opponent: string?)
		local first = home and home.warriors[1]
		local about = {
			warrior = warrior or (first and first.name),
			rules = rules or "classic",
			chosen = if opponent then { opponent } else {},
		}
		tidy_practice(about)
		if #about.chosen == 0 then
			local any = opponents(about)[1]
			about.chosen = if any then { any.name } else {}
		end
		go(pane, "practice", about)
	end

	local function finish_sign_in(status: string, message: string?)
		if flow then
			flow.over = status
			flow.message = message
		end
	end

	local poll_sign_in: (this: any) -> ()
	function poll_sign_in(this)
		if flow ~= this or this.over then
			return
		end
		out.ask("POST", `/v1/sign-in/{this.flow}`, nil, nil, function(status, answer)
			if flow ~= this then
				return
			end
			if status == 0 or status >= 500 then
				-- A dropped line does not end a sign-in; its code does when it runs out.
				if out.now() < this.ends then
					out.after(this.interval * 1000, function()
						poll_sign_in(this)
					end)
				else
					finish_sign_in("expired")
				end
			elseif status ~= 200 or type(answer) ~= "table" then
				finish_sign_in("failed", complaint(status, answer))
			elseif answer.status == "pending" then
				this.interval = math.clamp(tonumber(answer.interval) or this.interval, 1, 60)
				out.after(this.interval * 1000, function()
					poll_sign_in(this)
				end)
			elseif answer.status == "done" and type(answer.token) == "string" and type(answer.player) == "table" then
				token = answer.token
				me = { player = answer.player, warriors = {} }
				finish_sign_in("done")
				out.helper({ "token", "set" }, answer.token, function(ok, why)
					if not ok then
						this.message = `You are signed in until Tern restarts. {why}`
						out.render()
					end
				end)
				load_me()
			elseif answer.status == "deleted" then
				local days = words.left((tonumber(answer["until"]) or 0) - out.now())
				finish_sign_in("deleted", `You deleted your account not long ago. You can come back in {days}.`)
			else
				finish_sign_in(answer.status)
			end
			out.render()
		end)
	end

	local function sign_in(pane: Pane)
		if pane.screen ~= "account" then
			go(pane, "account")
		end
		if flow and not flow.over and out.now() < flow.ends then
			return
		end
		flow = nil
		out.ask(
			"POST",
			"/v1/sign-in",
			nil,
			nil,
			waiting(pane, "Asking GitHub for a code.", function(status: number, answer: any)
				if status ~= 200 then
					pane.bad = complaint(status, answer)
					return
				end
				local sound = type(answer) == "table"
					and type(answer.user_code) == "string"
					and string.match(answer.user_code, "^[%w%-]+$") ~= nil
					and #answer.user_code <= 20
					and type(answer.flow) == "string"
					and string.match(answer.flow, "^%w+$") ~= nil
					and #answer.flow <= 100
					and type(answer.expires_in) == "number"
					and type(answer.interval) == "number"
				if not sound then
					pane.bad = complaint(status, nil)
					return
				end
				local this: any = {
					flow = answer.flow,
					user_code = answer.user_code,
					interval = math.clamp(answer.interval, 1, 60),
					ends = out.now() + math.clamp(answer.expires_in, 0, 3600),
				}
				flow = this
				out.after(this.interval * 1000, function()
					poll_sign_in(this)
				end)
			end)
		)
	end

	local function submit(pane: Pane)
		local about = pane.about
		local season = season_of(about.ladder)
		if not token then
			sign_in(pane)
			return
		end
		local send = waiting(pane, "Sending it in.", function(status: number, answer: any)
			if status == 200 or status == 201 then
				seasons = {}
				load_me()
				load_ladders(true)
				go(pane, "ladder", { season = about.ladder, offset = 0 }, true)
				pane.note = `{answer.name} is on the ladder. Its first matches are being played.`
				load_season(pane, true)
			elseif status == 401 then
				forget_me()
				pane.bad = "You were signed out. Sign in and submit again."
			else
				local lines = { complaint(status, answer) }
				for _, problem in (type(answer) == "table" and answer.error and answer.error.problems) or {} do
					table.insert(lines, if problem.line then `line {problem.line}: {problem.message}` else problem.message)
				end
				pane.bad = table.concat(lines, "\n")
			end
		end)
		out.helper({ "source", about.warrior }, nil, function(ok, entry)
			if not ok then
				send(400, { error = { message = entry } })
				return
			end
			out.ask("POST", "/v1/warriors", token, {
				ladder = about.ladder,
				season = if season then season.id else nil,
				name = entry.name,
				source = entry.source,
				license = "MIT",
			}, send)
		end)
	end

	-- Asks the player's agent, in the folder of one of their warriors.
	-- Nothing tells whether one opened: a browser cannot open any, so the pane says what to do then.
	local function agent(pane: Pane, name: string, say: string?, hint: string?)
		out.helper(
			{ "guide", name },
			nil,
			waiting(pane, "Opening your agent.", function(ok, answer)
				if ok then
					out.open_agent(answer.ticket, answer.dir, say)
					pane.note = `If your agent does not open, start it yourself in {answer.dir}{hint or ""}.`
				else
					pane.bad = answer
				end
			end)
		)
	end

	local function tell_agent(pane: Pane)
		local film, about = pane.film, pane.about
		local star = film and film.fighters[about.side]
		if not star or not mine(star.name) then
			return
		end
		local names, deaths = {}, {}
		for i, fighter in film.fighters do
			names[i] = fighter.name
			deaths[i] = 0
		end
		local winner = if film.winner then film.winner + 1 else nil
		local result = words.result(names, winner, deaths, about.side)
		local function ask(id: string)
			agent(
				pane,
				star.name,
				`{star.name} {result} under the rules "{film.rules.name}". Run ./segfight explain {id} and tell me in plain words what happened. Then suggest one change, and wait for my answer before you make it.`,
				`, and tell it to run ./segfight explain {id}`
			)
		end
		if about.id then
			ask(about.id)
			return
		end
		-- A ladder match is saved first, so that the agent can look at it.
		out.helper(
			{ "keep" },
			about.record,
			waiting(pane, "Saving the match.", function(ok, answer)
				if ok then
					about.id = answer.id
					ask(answer.id)
				else
					pane.bad = answer
				end
			end)
		)
	end

	local events: { [string]: (pane: Pane, value: string) -> () } = {
		back = function(pane)
			local last = table.remove(pane.trail)
			if last then
				go(pane, last.screen, last.about, true)
				pane.film = last.film
			elseif pane.screen ~= "menu" then
				go(pane, "menu", nil, true)
			end
			load_home()
		end,

		menu = function(pane)
			go(pane, "menu", nil, true)
			table.clear(pane.trail)
			load_home()
		end,

		warriors = function(pane)
			go(pane, "warriors")
			load_home()
		end,

		create = function(pane, name)
			name = name:match("^%s*(.-)%s*$") :: string
			if name == "" then
				pane.bad = "Give it a name first."
				return
			end
			out.helper(
				{ "new", name },
				nil,
				waiting(pane, "Making its folder.", function(ok, why)
					if ok then
						load_home(function()
							go(pane, "warrior", { name = name })
						end)
					else
						pane.bad = why
					end
				end)
			)
		end,

		warrior = function(pane, name)
			go(pane, "warrior", { name = name })
			load_home()
			load_ladders()
			load_me()
		end,

		agent = function(pane, name)
			agent(pane, name)
		end,

		-- Tern shows a file in a block of its own, to read and to edit.
		source = function(_, name)
			local warrior = mine(name)
			if warrior then
				out.open(warrior.dir .. "/warrior.red")
			end
		end,

		practise = function(pane, name)
			practise(pane, if name ~= "" then name else nil)
		end,

		-- Practice settings.
		with = function(pane, name)
			pane.about.warrior = name
			tidy_practice(pane.about)
		end,
		under = function(pane, id)
			local about = pane.about
			about.rules = id
			tidy_practice(about)
			local rules = rules_by_id(id)
			-- A crowd fills up by itself; the player can still leave some out.
			if rules and (rules.fighters > 2 or #about.chosen == 0) then
				for _, opponent in opponents(about) do
					if #about.chosen < rules.fighters - 1 and not has(about.chosen, opponent.name) then
						table.insert(about.chosen, opponent.name)
					end
				end
			end
		end,
		against = function(pane, name)
			local about = pane.about
			local at = table.find(about.chosen, name)
			local rules = rules_by_id(about.rules)
			if at then
				table.remove(about.chosen, at)
			elseif rules and rules.fighters > 2 then
				if #about.chosen < rules.fighters - 1 then
					table.insert(about.chosen, name)
				else
					pane.note = `{rules.name} takes {rules.fighters} warriors. Leave one out first.`
				end
			else
				about.chosen = { name }
			end
		end,
		fight = function(pane)
			local about = pane.about
			if not about.warrior or #about.chosen == 0 then
				pane.bad = "Pick an opponent first."
				return
			end
			local args = { "practice", about.warrior }
			for _, name in about.chosen do
				table.insert(args, name)
			end
			about.seed = (about.seed or 0) + 1
			for _, more in { "--rules", about.rules, "--seed", tostring(about.seed) } do
				table.insert(args, more)
			end
			out.helper(
				args,
				nil,
				waiting(pane, "Playing.", function(ok, answer)
					if ok then
						load_home()
						watch(pane, answer.id, answer)
					else
						pane.bad = answer
					end
				end)
			)
		end,

		replays = function(pane)
			go(pane, "replays")
			load_home()
		end,
		watch = function(pane, id)
			watch(pane, id)
		end,

		ladder = function(pane, id)
			local season = if id ~= "" then id else "weekly"
			go(pane, "ladder", { season = season, offset = 0 }, pane.screen == "ladder")
			load_ladders()
			load_season(pane)
			load_me()
		end,
		page = function(pane, offset)
			pane.about.offset = math.max(0, tonumber(offset) or 0)
			load_season(pane)
		end,

		-- A warrior on the ladder.
		entry = function(pane, id)
			go(pane, "entry", { id = id })
			local about = pane.about
			local got = waiting(pane, "Looking it up.", function(status: number, answer: any)
				if status == 200 then
					about.entry = answer
				else
					pane.bad = complaint(status, answer)
				end
			end)
			out.ask("GET", `/v1/warriors/{id}`, nil, nil, got)
			out.ask("GET", `/v1/warriors/{id}/matches?limit=20`, nil, nil, function(status, answer)
				if status == 200 then
					about.matches = answer.matches
					out.render()
				end
			end)
		end,
		watch_match = function(pane, id)
			out.ask(
				"GET",
				`/v1/matches/{id}`,
				nil,
				nil,
				waiting(pane, "Fetching the match.", function(status: number, answer: any, text: string)
					if status ~= 200 then
						pane.bad = complaint(status, answer)
						return
					end
					out.helper(
						{ "film", "-" },
						text,
						waiting(pane, "Setting up the match.", function(ok, film)
							if ok then
								show_film(pane, film, { record = text })
							else
								pane.bad = film
							end
						end)
					)
				end)
			)
		end,
		rival = function(pane)
			local entry = pane.about.entry
			local season = season_of(entry.season)
			out.helper(
				{ "rival", entry.name, "--rules", if season then season.rules.id else "classic" },
				entry.source,
				waiting(pane, "Saving it.", function(ok, why)
					if ok then
						load_home(function()
							practise(pane, nil, if season then season.rules.id else nil, entry.name)
						end)
					else
						pane.bad = why
					end
				end)
			)
		end,

		tell = tell_agent,
		picture = function(pane)
			local about = pane.about
			out.helper(
				{ "picture", about.id or "-", "--side", tostring(about.side - 1) },
				if about.id then nil else about.record,
				waiting(pane, "Drawing the picture.", function(ok, answer)
					if ok then
						out.open(answer.file)
						pane.note = `Saved as {answer.file}`
					else
						pane.bad = answer
					end
				end)
			)
		end,

		-- Entering the ladder.
		enter = function(pane, value)
			local ladder, name = value:match("^(%w+) (.+)$")
			if ladder and name then
				go(pane, "submit", { ladder = ladder, warrior = name })
				load_ladders()
			end
		end,
		submit = submit,

		account = function(pane)
			go(pane, "account")
			load_me()
		end,
		sign_in = sign_in,
		copy_code = function(pane)
			if flow then
				out.copy(flow.user_code)
				pane.note = "Copied."
			end
		end,
		open_github = function()
			if flow then
				out.browse(GITHUB)
			end
		end,
		sign_out = function(pane)
			out.ask("POST", "/v1/sign-out", token, nil, function() end)
			forget_me()
			flow = nil
			pane.note = "You are signed out on this computer."
		end,
		sign_out_all = function(pane)
			out.ask(
				"POST",
				"/v1/sign-out/all",
				token,
				nil,
				waiting(pane, "Signing out everywhere.", function(status: number, answer: any)
					if status == 200 or status == 401 then
						forget_me()
						flow = nil
						pane.note = "You are signed out on every computer."
					else
						pane.bad = complaint(status, answer)
					end
				end)
			)
		end,
		delete_account = function(pane)
			out.ask(
				"DELETE",
				"/v1/me",
				token,
				{ confirm = "delete" },
				waiting(pane, "Deleting your account.", function(status: number, answer: any)
					if status == 200 then
						forget_me()
						flow = nil
						pane.note =
							"Your account is deleted. Your warriors play on under \"deleted player\". You can sign in again after 30 days."
					else
						pane.bad = complaint(status, answer)
					end
				end)
			)
		end,

		rules = function(pane)
			go(pane, "rules")
			load_ladders()
		end,
		calm = function()
			calm = not calm
			out.remember("calm", calm)
		end,
		camera = function(_, value)
			camera = value
			out.remember("camera", value)
		end,
		updates = function()
			local updates = out.updates()
			if updates then
				updates.switch()
			end
		end,
		update_now = function()
			local updates = out.updates()
			if updates then
				updates.install_now()
			end
		end,
		changes = function()
			local updates = out.updates()
			if updates then
				out.browse(updates.view().changes)
			end
		end,
	}

	-- What each screen shows.

	-- This week's rules, the permanent ones, then the weeks to come, as they follow each other.
	local function rules_in_order(): { any }
		local first, permanent, weeks = {}, {}, {}
		local week = season_of("weekly")
		local at = nil
		for _, item in if home then home.rules else {} do
			if item.id == "classic" or item.id == "experimental" then
				table.insert(permanent, item)
			else
				table.insert(weeks, item)
				if week and week.rules.id == item.id then
					at = #weeks
					first = { item }
				end
			end
		end
		local list = table.move(permanent, 1, #permanent, #first + 1, first)
		for step = 1, if at then #weeks - 1 else #weeks do
			table.insert(list, weeks[((at or 0) + step - 1) % #weeks + 1])
		end
		return list
	end

	local function rank_line(): string
		if not token then
			return "not signed in"
		end
		local season = season_of("weekly")
		local own = season and me and find(me.warriors, "season", season.id)
		if own and own.standing then
			return `{words.place(own.standing.rank)} this week`
		end
		return if me then "not entered this week" else "signed in"
	end

	local function ends(season: any): string
		if season.ends_at then
			return `Ends in {words.left(season.ends_at - out.now())}.`
		end
		return if season.ended_at then "Over. These standings are final." else "Never ends."
	end

	local views: { [string]: (pane: Pane) -> any } = {
		menu = function()
			local count = if home then #home.warriors else 0
			local first = home and home.warriors[1]
			local week = season_of("weekly")
			local updates = out.updates()
			return {
				items = {
					{
						event = "warriors",
						label = "My warriors",
						note = if not home
							then ""
							elseif count == 0 then "none yet, start here"
							elseif count == 1 and first.length then `{first.name}, {words.count(first.length, "instruction")}`
							else words.count(count, "warrior"),
					},
					{ event = "ladder", label = "Ladder", note = rank_line() },
					{ event = "practise", label = "Practice match", note = if count == 0 then "name a warrior first" else "no sign-in needed", off = count == 0 },
					{
						event = "replays",
						label = "Replays",
						note = if home then `{words.number(#home.replays)} saved` else "",
						off = home ~= nil and #home.replays == 0,
					},
				},
				cells = if week then week.rules.core_size else nil,
				week = if week then `This week: {week.rules.name}. {week.rules.summary} {ends(week)}` else ladders_bad,
				account = if me then me.player.name elseif token then "Account" else "Sign in",
				update = if updates then updates.view() else nil,
			}
		end,

		warriors = function()
			local list = {}
			for _, warrior in if home then home.warriors else {} do
				table.insert(list, {
					name = warrior.name,
					note = if warrior.length then words.count(warrior.length, "instruction") else "does not assemble",
					strategy = warrior.strategy,
				})
			end
			return { list = list, loading = home == nil }
		end,

		warrior = function(pane)
			local warrior = mine(pane.about.name)
			if not warrior then
				return { name = pane.about.name, missing = home ~= nil }
			end
			local places = {}
			for _, ladder in LADDERS do
				local season = season_of(ladder.id)
				if season then
					local own = me and find(me.warriors, "season", season.id)
					local here = own and own.name == warrior.name and own.standing
					table.insert(places, {
						ladder = ladder.id,
						label = if ladder.id == "weekly" then `This week: {season.rules.name}` else ladder.label,
						note = if here
							then `{words.place(own.standing.rank)}, rated {own.standing.rating}`
							elseif own then `{own.name} is in`
							else "",
						fits = has(warrior.fits, season.rules.id) or not find(home.rules, "id", season.rules.id),
					})
				end
			end
			return {
				name = warrior.name,
				strategy = warrior.strategy,
				length = warrior.length and words.count(warrior.length, "instruction"),
				problems = warrior.problems,
				places = places,
				offline = ladders_bad,
				dir = warrior.dir,
			}
		end,

		practice = function(pane)
			local about = pane.about
			local rules = {}
			local week = season_of("weekly")
			for _, item in rules_in_order() do
				table.insert(rules, {
					id = item.id,
					label = if week and week.rules.id == item.id then `{item.name} (this week)` else item.name,
				})
			end
			if week and home and not find(home.rules, "id", week.rules.id) then
				table.insert(rules, 1, { id = week.rules.id, label = `{week.rules.name} (this week)` })
			end
			local own = {}
			for _, warrior in if home then home.warriors else {} do
				table.insert(own, { id = warrior.name, label = warrior.name })
			end
			local chosen = rules_by_id(about.rules)
			local warrior = mine(about.warrior or "")
			local list = opponents(about)
			for _, opponent in list do
				opponent.chosen = has(about.chosen, opponent.name)
			end
			return {
				warriors = own,
				warrior = about.warrior,
				rules = rules,
				rule = about.rules,
				facts = if chosen then `{chosen.summary} {words.rules(chosen)}.` else "",
				many = chosen ~= nil and chosen.fighters > 2,
				opponents = list,
				refused = if warrior and not has(warrior.fits, about.rules)
					then if warrior.length
						then `{warrior.name} breaks these rules. Its agent can say why.`
						else `{warrior.name} does not assemble yet.`
					else nil,
				ready = #about.chosen > 0,
			}
		end,

		replays = function()
			local list = {}
			for _, replay in if home then home.replays else {} do
				local side = 1
				for i, name in replay.names do
					if mine(name) then
						side = i
						break
					end
				end
				local winner = if replay.winner then replay.winner + 1 else nil
				table.insert(list, {
					id = replay.id,
					name = replay.names[side],
					result = words.result(replay.names, winner, replay.deaths, side),
					note = `{replay.rules}, {words.count(replay.turns, "turn")}`,
				})
			end
			return { list = list, loading = home == nil }
		end,

		match = function(pane)
			local about = pane.about
			local film = pane.film
			local star = film and film.fighters[about.side]
			local score = about.score
			return {
				side = about.side,
				score = score
					and `Over {score.rounds} matches: {score.wins} won, {score.losses} lost, {score.ties} tied.`,
				agent = star ~= nil and mine(star.name) ~= nil,
				facts = film and `{film.rules.name}: {words.rules(film.rules)}.`,
			}
		end,

		ladder = function(pane)
			local about = pane.about
			local season = season_of(about.season)
			local held = seasons[`{about.season}/{about.offset or 0}`]
			local rows = {}
			for _, row in if held then held.standings else {} do
				table.insert(rows, {
					id = tostring(row.warrior),
					rank = words.number(row.rank),
					name = row.name,
					player = if row.house then "the house" else row.player,
					rating = tostring(row.rating),
					record = `{row.wins} / {row.losses} / {row.ties}`,
					you = me ~= nil and not row.house and row.player == me.player.name,
				})
			end
			local tabs = {}
			for _, ladder in LADDERS do
				table.insert(tabs, { id = ladder.id, label = ladder.label, on = about.season == ladder.id })
			end
			local past = {}
			for _, week in if ladders then ladders.past_weeks else {} do
				table.insert(past, { id = week.id, label = `{week.rules.name} ({week.id:gsub("%-", " ")})` })
			end
			local offset, total = about.offset or 0, if held then held.total else 0
			return {
				tabs = tabs,
				past = past,
				season = about.season,
				title = if season then season.rules.name else "Ladder",
				facts = if season then `{words.rules(season.rules)}. {ends(season)}` else nil,
				rows = rows,
				loading = held == nil and pane.bad == nil,
				before = if offset > 0 then tostring(offset - PAGE) else nil,
				after = if offset + PAGE < total then tostring(offset + PAGE) else nil,
				range = if total > PAGE
					then `{offset + 1} to {math.min(offset + PAGE, total)} of {words.number(total)}`
					else nil,
			}
		end,

		entry = function(pane)
			local entry = pane.about.entry
			if not entry then
				return { loading = pane.bad == nil }
			end
			local matches = {}
			for _, match in pane.about.matches or {} do
				local names = {}
				for _, opponent in match.opponents do
					table.insert(names, opponent.name)
				end
				local rivals = if #names > 2 then `{#names} others` else words.list(names)
				local said = if match.result == "win" then "beat" elseif match.result == "loss" then "lost to" else "tied with"
				table.insert(matches, {
					id = tostring(match.id),
					result = `{said} {rivals}`,
					note = words.count(match.turns, "turn"),
				})
			end
			local place = entry.standing
			local season = season_of(entry.season)
			return {
				name = entry.name,
				by = if entry.house then "A house warrior, made for Segfight" else `by {entry.player}`,
				place = if place
					then `{words.place(place.rank)} in {if season then season.rules.name else entry.season}, rated {place.rating}. {place.wins} won, {place.losses} lost, {place.ties} tied.`
					elseif not entry.active then "Replaced by a newer warrior."
					else "Not ranked yet.",
				strategy = entry.strategy,
				source = entry.source,
				matches = matches,
				practise = home ~= nil and #home.warriors > 0 and not (me and entry.player == me.player.name),
			}
		end,

		submit = function(pane)
			local about = pane.about
			local season = season_of(about.ladder)
			local own = season and me and find(me.warriors, "season", season.id)
			return {
				name = about.warrior,
				ladder = if season then season.rules.name else about.ladder,
				ends = season and season.ends_at and ends(season),
				replaces = own and own.name,
				signed_in = token ~= nil,
			}
		end,

		account = function()
			if token then
				return {
					player = if me then me.player.name else "Account",
					others = if me then me.other_sign_ins else nil,
					message = flow and flow.message,
				}
			end
			if flow and not flow.over then
				return {
					code = flow.user_code,
					url = GITHUB,
					left = words.left(flow.ends - out.now()),
				}
			end
			local why = nil
			if flow then
				why = if flow.over == "denied"
					then "GitHub says you declined. Nothing was changed."
					elseif flow.over == "expired" then "The code ran out. Get a new one."
					elseif flow.over == "not_allowed" then "This ladder does not take new players at the moment."
					else flow.message
			end
			return { why = why }
		end,

		rules = function()
			local list = {}
			local week = season_of("weekly")
			for _, item in rules_in_order() do
				table.insert(list, {
					name = item.name,
					summary = item.summary,
					facts = `{words.rules(item)}.`,
					now = week ~= nil and week.rules.id == item.id,
				})
			end
			return { list = list }
		end,
	}

	function self.init(saved: any): Pane
		local pane: Pane = {
			screen = "menu",
			trail = {},
			about = {},
			visit = 0,
		}
		-- After a reload, back to where the player was; a film is set up again.
		if type(saved) == "table" and views[saved.screen] and type(saved.about) == "table" then
			if saved.screen == "match" then
				if type(saved.about.id) == "string" then
					watch(pane, saved.about.id, saved.about.score)
				end
			elseif saved.screen ~= "entry" then
				go(pane, saved.screen, saved.about)
			end
		end
		load_home()
		load_ladders()
		if pane.screen == "ladder" then
			load_season(pane)
		end
		return pane
	end

	function self.save(pane: Pane): any
		local about = pane.about
		return {
			screen = pane.screen,
			about = if pane.screen == "match" then { id = about.id, score = about.score } else about,
		}
	end

	function self.signing_in(): boolean
		return flow ~= nil and not flow.over
	end

	-- Reads the token stored by an earlier session.
	function self.start()
		out.helper({ "token", "get" }, nil, function(ok, answer)
			if ok and answer.token and not token then
				token = answer.token
				load_me()
			end
		end)
	end

	-- The player is back in a pane: a warrior may have been edited meanwhile.
	function self.returned()
		load_home()
	end

	function self.event(pane: Pane, name: string, value: string)
		local handler = events[name]
		if handler and not pane.busy or name == "back" or name == "menu" then
			if name ~= "back" and name ~= "menu" then
				pane.bad, pane.note = nil, nil
			end
			handler(pane, value)
		end
	end

	function self.model(pane: Pane): any
		return {
			screen = pane.screen,
			visit = pane.visit,
			view = views[pane.screen](pane),
			film = pane.film,
			busy = pane.busy,
			bad = pane.bad or home_bad,
			note = pane.note,
			calm = calm,
			camera = camera,
			size = pane.size,
		}
	end

	return self
end

return app
