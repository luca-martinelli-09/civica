<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import FamilyAvatar from '../family-avatar.svelte';
	import FamilySwitch from '../family-switch.svelte';
	import PersonDocuments from '../person-documents.svelte';
	import { shown } from '../famiglia.svelte.js';
	import type { PageProps } from './$types';

	/** I documenti della famiglia, per persona: emessi dalla segreteria e registrati dalla famiglia. */
	let { data }: PageProps = $props();

	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const groups = $derived(data.docs.filter((g) => ids.has(g.person.id)));
	const signer = $derived(data.family.find((p) => p.relation === 'self')?.id);
</script>

<svelte:head><title>{m.portal_nav_documents()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_documents()} description={m.portal_documents_page_hint()}>
	{#snippet toolbar()}<FamilySwitch family={data.family} />{/snippet}
</PageHeader>

<!-- due colonne solo se ci sono più persone: una sola card occupa tutta la larghezza -->
<div class={['grid items-start gap-5', groups.length > 1 && 'xl:grid-cols-2']}>
	{#each groups as g (g.person.id)}
		<PersonDocuments person={g.person} docs={g.documents} issued={g.issued} {signer}>
			{#snippet heading()}
				<FamilyAvatar person={g.person} family={data.family} size={36} />
				<a
					href={resolve('/portale/persona/[id]', { id: g.person.id })}
					class="group flex min-w-0 items-center gap-1 rounded-sm outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
				>
					<h2 class="truncate type-section group-hover:underline">
						{g.person.first_name}
						{g.person.last_name}
					</h2>
					<ChevronRightIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
				</a>
			{/snippet}
		</PersonDocuments>
	{/each}
</div>
