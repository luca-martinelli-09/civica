<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import { resolve } from '$app/paths';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import FamilyAvatar from '../family-avatar.svelte';
	import { shown } from '../famiglia.svelte.js';
	import type { PageProps } from './$types';

	/**
	 * I documenti della famiglia, per persona: tipo, scadenza e stato. Si registrano e si
	 * aggiornano dalla scheda della persona, nella sezione Documenti.
	 */
	let { data }: PageProps = $props();

	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const groups = $derived(data.docs.filter((g) => ids.has(g.person.id)));
	// prima quelli scaduti, poi in scadenza, poi gli altri; lo storico (non correnti) in fondo
	const order = { expired: 0, expiring: 1, ok: 2 } as Record<string, number>;
	const sorted = (list: (typeof groups)[number]['documents']) =>
		[...list].sort(
			(a, b) =>
				Number(b.current) - Number(a.current) || (order[a.light] ?? 3) - (order[b.light] ?? 3)
		);
</script>

<svelte:head><title>{m.portal_nav_documents()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_documents()} description={m.portal_documents_hint()} />

<div class="grid items-start gap-5 lg:grid-cols-2">
	{#each groups as g (g.person.id)}
		<section class="flex flex-col gap-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10 md:p-6">
			<header class="flex items-center gap-3">
				<FamilyAvatar person={g.person} family={data.family} size={36} />
				<h2 class="min-w-0 flex-1 truncate type-section">
					{g.person.first_name}
					{g.person.last_name}
				</h2>
				<Button
					variant="ghost"
					size="sm"
					href="{resolve('/portale/persona/[id]', { id: g.person.id })}#documenti"
				>
					{m.portal_manage()}
					<ChevronRightIcon data-icon="inline-end" />
				</Button>
			</header>
			{#if g.documents.length === 0}
				<EmptyState compact title={m.portal_documents_none()} />
			{:else}
				<ul class="-my-2 flex flex-col divide-y">
					{#each sorted(g.documents) as d (d.id)}
						<li class="flex items-center gap-3 py-3" class:opacity-60={!d.current}>
							<span
								class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
								aria-hidden="true"><FileTextIcon class="size-4" /></span
							>
							<span class="flex min-w-0 flex-1 flex-col">
								<span class="truncate font-medium">{d.type_name}</span>
								<span class="text-sm text-muted-foreground">
									{d.expires_on
										? m.portal_doc_until({ date: date(d.expires_on) })
										: (d.file_name ?? '')}
								</span>
							</span>
							{#if d.status === 'uploaded'}
								<Chip tone="muted">{m.portal_doc_to_check()}</Chip>
							{/if}
							{#if d.light === 'expired'}
								<Chip tone="danger">{m.portal_doc_expired()}</Chip>
							{:else if d.light === 'expiring'}
								<Chip tone="warning">{m.portal_doc_expiring()}</Chip>
							{:else}
								<Chip tone="success">{m.portal_doc_ok()}</Chip>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</section>
	{/each}
</div>
