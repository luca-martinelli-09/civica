<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import UserIcon from '@lucide/svelte/icons/user';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import * as Command from '#lib/components/ui/command/index.js';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { searchDialog } from '#lib/search-dialog.svelte.js';

	/** Ricerca globale (Ctrl/⌘+K): la fa il server, filtrata dai permessi dell'operatore. Montata una
	 * volta nel layout, perché sul telefono il menu laterale non è sempre presente. */
	let query = $state('');
	let results = $state<Schemas['PersonRow'][]>([]);
	let organizations = $state<Schemas['PartyRow'][]>([]);
	let error = $state<string | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;
	// solo l'ultima ricerca scrive i risultati: le risposte arrivate tardi si ignorano
	let latest = 0;
	const sidebar = Sidebar.useSidebar();

	function onkeydown(e: KeyboardEvent) {
		if (e.key === 'k' && (e.metaKey || e.ctrlKey)) {
			e.preventDefault();
			searchDialog.open = !searchDialog.open;
		}
	}

	function search() {
		clearTimeout(timer);
		timer = setTimeout(async () => {
			const q = query;
			const n = ++latest;
			if (q.trim().length < 2) {
				results = [];
				organizations = [];
				error = null;
				return;
			}
			const orgs = new URLSearchParams({ q, kind: 'organization', per_page: '5' });
			// una fonte che fallisce non toglie i risultati dell'altra
			const [people, parties] = await Promise.allSettled([
				api<Schemas['PersonRow'][]>(`/search?${new URLSearchParams({ q })}`),
				api<Schemas['Page_PartyRow']>(`/parties?${orgs}`).then((p) => p.items)
			]);
			if (n !== latest) return;
			results = people.status === 'fulfilled' ? people.value : [];
			organizations = parties.status === 'fulfilled' ? parties.value : [];
			const failed = [people, parties].find(
				(r): r is PromiseRejectedResult => r.status === 'rejected'
			);
			error = failed
				? failed.reason instanceof ApiError
					? failed.reason.message
					: m.error_internal()
				: null;
		}, 150);
	}

	function pick(href: string) {
		searchDialog.open = false;
		query = '';
		latest++;
		error = null;
		results = [];
		organizations = [];
		sidebar.setOpenMobile(false);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- href viene da resolve()
		goto(href);
	}
</script>

<svelte:window {onkeydown} />

<Command.Dialog
	bind:open={searchDialog.open}
	shouldFilter={false}
	class="top-4 sm:top-1/3"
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
		{:else if error}
			<p role="alert" class="px-2 py-3 text-sm text-destructive">{error}</p>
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
