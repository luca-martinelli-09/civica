<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RichText from '#lib/components/app/rich-text.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { kindName } from '#lib/notices.js';
	import { m } from '#lib/paraglide/messages.js';
	import NoticeForm from '../notice-form.svelte';
	import type { PageProps } from './$types';

	/** Un'informativa: la bozza si modifica, quella pubblicata si legge. */
	let { data }: PageProps = $props();
	const n = $derived(data.notice);
	const archived = $derived(!!data.kinds.find((k) => k.code === n.kind)?.archived);
	const list = $derived(
		`${resolve('/(app)/impostazioni/informative')}?entita=${n.legal_entity_id}`
	);
</script>

<svelte:head><title>{n.title} · {data.site.name}</title></svelte:head>

{#if n.published_at}
	<PageHeader
		title={n.title}
		description={m.notices_locked_hint()}
		crumbs={[{ label: m.notices_title(), href: list }]}
	>
		{#if !n.retired_at && !archived}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
			<Button href={`${resolve('/(app)/impostazioni/informative/nuova')}?da=${n.id}`}
				>{m.notices_new_version()}</Button
			>
		{/if}
	</PageHeader>
	<PageSection title={kindName(data.kinds, n.kind)}>
		{#snippet description()}
			{m.notices_version({ version: n.version })} · {n.locale} ·
			{n.retired_at
				? m.notices_retired({ date: date(n.retired_at) })
				: m.notices_published({ date: date(n.published_at!) })}
		{/snippet}
		<RichText html={n.body} class="max-w-4xl" />
	</PageSection>
{:else}
	{#key n.id}<NoticeForm notice={n} entity={n.legal_entity_id} kinds={data.kinds} />{/key}
{/if}
