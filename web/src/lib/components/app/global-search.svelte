<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import SearchIcon from '@lucide/svelte/icons/search';
	import UserIcon from '@lucide/svelte/icons/user';
	import { api, type Schemas } from '#lib/api.js';
	import * as Command from '#lib/components/ui/command/index.js';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Ricerca globale (Ctrl/⌘+K): la fa il server, filtrata dai permessi dell'operatore. */
	let open = $state(false);
	let query = $state('');
	let results = $state<Schemas['PersonRow'][]>([]);
	let organizations = $state<Schemas['PartyRow'][]>([]);
	let timer: ReturnType<typeof setTimeout> | undefined;
	const sidebar = Sidebar.useSidebar();

	function onkeydown(e: KeyboardEvent) {
		if (e.key === 'k' && (e.metaKey || e.ctrlKey)) {
			e.preventDefault();
			open = !open;
		}
	}

	function search() {
		clearTimeout(timer);
		timer = setTimeout(async () => {
			const q = query;
			if (q.trim().length < 2) {
				results = [];
				organizations = [];
				return;
			}
			const orgs = new URLSearchParams({ q, kind: 'organization', per_page: '5' });
			[results, organizations] = await Promise.all([
				api<Schemas['PersonRow'][]>(`/search?${new URLSearchParams({ q })}`),
				api<Schemas['Page_PartyRow']>(`/parties?${orgs}`).then((p) => p.items)
			]);
		}, 150);
	}

	function pick(href: string) {
		open = false;
		query = '';
		results = [];
		organizations = [];
		sidebar.setOpenMobile(false);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- href viene da resolve()
		goto(href);
	}

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
</script>

<svelte:window {onkeydown} />

<Sidebar.MenuButton onclick={() => (open = true)} class="text-muted-foreground">
	<SearchIcon />
	<span>{m.search_open()}</span>
	<kbd class="ml-auto text-xs">Ctrl K</kbd>
</Sidebar.MenuButton>

<Command.Dialog
	bind:open
	shouldFilter={false}
	title={m.search_open()}
	description={m.search_placeholder()}
>
	<Command.Input placeholder={m.search_placeholder()} bind:value={query} oninput={search} />
	<Command.List>
		{#if query.trim().length < 2}
			<div class="flex flex-col gap-3 px-2 py-6 text-center text-sm text-muted-foreground">
				<p>{m.search_hint()}</p>
				<p class="flex flex-wrap justify-center gap-x-4 gap-y-1 text-xs pointer-coarse:hidden">
					<span
						><kbd class="rounded border px-1 font-sans">↑</kbd>
						<kbd class="rounded border px-1 font-sans">↓</kbd>
						{m.search_key_move()}</span
					>
					<span><kbd class="rounded border px-1 font-sans">↵</kbd> {m.search_key_open()}</span>
					<span><kbd class="rounded border px-1 font-sans">Esc</kbd> {m.search_key_close()}</span>
				</p>
			</div>
		{:else}
			<Command.Empty>{m.search_empty()}</Command.Empty>
		{/if}
		{#if results.length > 0}
			<Command.Group heading={m.nav_people()}>
				{#each results as person (person.id)}
					<Command.Item
						value={person.id}
						onSelect={() => pick(resolve('/(app)/persone/[id]', { id: person.id }))}
					>
						<UserIcon />
						<span class="font-medium">{person.last_name} {person.first_name}</span>
						<span class="ml-auto truncate text-xs text-muted-foreground">
							{[person.birth_date && date(person.birth_date), person.tax_code, person.city]
								.filter(Boolean)
								.join(' · ')}
						</span>
					</Command.Item>
				{/each}
			</Command.Group>
		{/if}
		{#if organizations.length > 0}
			<Command.Group heading={m.nav_organizations()}>
				{#each organizations as org (org.id)}
					<Command.Item
						value={org.id}
						onSelect={() => pick(resolve('/(app)/organizzazioni/[id]', { id: org.id }))}
					>
						<Building2Icon />
						<span class="font-medium">{org.display_name}</span>
						{#if org.tax_code}
							<span class="ml-auto truncate text-xs text-muted-foreground">{org.tax_code}</span>
						{/if}
					</Command.Item>
				{/each}
			</Command.Group>
		{/if}
	</Command.List>
</Command.Dialog>
