--!strict
-- Keeps a copy that came from GitHub up to date. Installing reloads every plugin in the player's
-- Tern, so it waits for a quiet moment, and tries a version once a day at most.
-- Tern notes where a git install came from in `.tern-origin.json`; a linked or folder install has no
-- such note and is left alone.

local update = {}

local HOUR = 60 * 60
local EVERY = 6 * HOUR -- between two looks at GitHub
local AGAIN = 24 * HOUR -- before trying the same version again
local NEWS = 24 * HOUR -- how long the menu mentions an update
local BEAT = 10 * 60 * 1000 -- ms

export type Origin = {
	manifest: string, -- the newest plugin.toml
	changes: string, -- the changelog to read
	source: string, -- what `tern plugin install` takes
}

-- Where the copy came from, or nil when that is not a place to update from.
function update.origin(record: any): Origin?
	if type(record) ~= "table" or type(record.url) ~= "string" or type(record.path) ~= "string" then
		return nil
	end
	local url: string, path: string = record.url, record.path
	local owner, repo = url:match("^https://github%.com/([%w%-_.]+)/([%w%-_.]+)$")
	if not owner then
		owner, repo = url:match("^git@github%.com:([%w%-_.]+)/([%w%-_.]+)$")
	end
	if not (owner and repo) or path == "" or path:find("[^%w%-_./]") or path:find("..", 1, true) then
		return nil
	end
	repo = (repo :: string):gsub("%.git$", "")
	return {
		manifest = `https://raw.githubusercontent.com/{owner}/{repo}/HEAD/{path}/plugin.toml`,
		changes = `https://github.com/{owner}/{repo}/blob/HEAD/CHANGELOG.md`,
		source = `github.com/{owner}/{repo}/{path}`,
	}
end

-- The version a plugin.toml names.
function update.version(manifest: string): string?
	return ("\n" .. manifest):match('\nversion%s*=%s*"(%d+%.%d+%.%d+)"')
end

function update.newer(a: string, b: string): boolean
	local x, y = a:split("."), b:split(".")
	for i = 1, 3 do
		local m, n = tonumber(x[i]) or 0, tonumber(y[i]) or 0
		if m ~= n then
			return m > n
		end
	end
	return false
end

export type Outside = {
	own: string, -- this copy's version
	origin: Origin,
	-- Fetches the newest manifest; nil when GitHub cannot be reached.
	look: (address: string, done: (manifest: string?) -> ()) -> (),
	install: (source: string, done: (ok: boolean, why: string) -> ()) -> (),
	-- Whether nobody would be disturbed now.
	quiet: () -> boolean,
	after: (ms: number, fn: () -> ()) -> (),
	now: () -> number,
	remember: (key: string, value: any) -> (),
	recall: (key: string) -> any,
	render: () -> (),
}

function update.new(out: Outside)
	local self = {}
	local running = false

	-- { at, latest, tried, tried_at, why }: kept, since an install ends this very program.
	local function known(): any
		local value = out.recall("update")
		return if type(value) == "table" then value else {}
	end
	local function note(changes: { [string]: any })
		local value = table.clone(known())
		for key, change in changes do
			value[key] = change
		end
		out.remember("update", value)
	end
	local function waiting(): string?
		local latest = known().latest
		return if type(latest) == "string" and update.newer(latest, out.own) then latest else nil
	end
	local function by_hand(): boolean
		return out.recall("updates_by_hand") == true
	end

	local function install(version: string)
		running = true
		note({ tried = version, tried_at = out.now(), why = "" })
		out.install(out.origin.source, function(ok, why)
			-- After a success this program is replaced, usually before it gets here.
			running = false
			if not ok then
				note({ why = why })
			end
			out.render()
		end)
		out.render()
	end

	local function install_if_quiet()
		local version, state = waiting(), known()
		local tried = version ~= nil and state.tried == version and out.now() - (state.tried_at or 0) < AGAIN
		if version and not running and not tried and not by_hand() and out.quiet() then
			install(version)
		end
	end

	local function beat()
		out.after(BEAT, beat)
		local at = known().at
		if type(at) == "number" and out.now() - at < EVERY and out.now() >= at then
			install_if_quiet()
			return
		end
		out.look(out.origin.manifest, function(manifest)
			if manifest then
				note({ at = out.now(), latest = update.version(manifest) })
				out.render()
				install_if_quiet()
			end
		end)
	end

	function self.start()
		local ran = out.recall("ran")
		if ran ~= out.own then
			out.remember("ran", out.own)
			if type(ran) == "string" and update.newer(out.own, ran) then
				out.remember("updated_at", out.now())
			end
		end
		-- Not in the first minute: Tern may be starting, and the player about to open a pane.
		out.after(60 * 1000, beat)
	end

	function self.switch()
		out.remember("updates_by_hand", not by_hand())
	end

	function self.install_now()
		local version = waiting()
		if version and not running then
			install(version)
		end
	end

	-- What the menu shows.
	function self.view(): any
		local version, state = waiting(), known()
		local updated = out.recall("updated_at")
		local view: any = { by_hand = by_hand(), changes = out.origin.changes }
		if running then
			view.text = "Updating. This pane comes back by itself."
		elseif version then
			local failed = state.tried == version and type(state.why) == "string" and state.why ~= ""
			view.text = if failed
				then `Version {version} could not be installed: {state.why}`
				elseif by_hand() then `Version {version} is out.`
				else `Version {version} is out. It installs itself once you have left Segfight alone for ten minutes.`
			view.offer = true
		elseif type(updated) == "number" and out.now() - updated < NEWS then
			view.text = `Updated to version {out.own}.`
			view.news = true
		end
		return view
	end

	return self
end

return update
