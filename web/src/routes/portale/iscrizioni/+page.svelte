<script lang="ts">
	import ClipboardPenIcon from '@lucide/svelte/icons/clipboard-pen';
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import EnrollmentCard from '../enrollment-card.svelte';
	import { shown } from '../famiglia.svelte.js';
	import { dues } from '../rate.js';
	import type { PageProps } from './$types';

	/** Le iscrizioni della famiglia: in corso e concluse; ognuna apre il dettaglio. */
	let { data }: PageProps = $props();

	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const many = $derived(ids.size > 1);
	const mine = $derived(data.people.filter((d) => ids.has(d.person.id)));
	const open = $derived(dues(mine));
	const all = $derived(mine.flatMap((d) => d.enrollments.map((e) => ({ e, d }))));
	const ENDED = ['withdrawn', 'transferred', 'rejected'];
	const current = $derived(all.filter((x) => !ENDED.includes(x.e.status)));
	const ended = $derived(all.filter((x) => ENDED.includes(x.e.status)));
	const left = (x: (typeof all)[number]) =>
		open.filter((i) => i.person.id === x.d.person.id && i.offer_id === x.e.offer_id);
	const charged = (x: (typeof all)[number]) => x.d.charges.some((c) => c.offer_id === x.e.offer_id);
</script>

<svelte:head><title>{m.portal_enrollments_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_enrollments_title()} description={m.portal_enrollments_description()}>
	<Button href={resolve('/portale/iscrizione')}>
		<ClipboardPenIcon data-icon="inline-start" />
		{m.portal_enroll_cta()}
	</Button>
</PageHeader>

<PageSection title={m.portal_enrollments_current()} count={current.length}>
	{#if current.length === 0}
		<EmptyState title={m.portal_no_enrollments()} description={m.portal_no_enrollments_hint()}>
			{#snippet action()}
				<Button href={resolve('/portale/iscrizione')}>{m.portal_enroll_cta()}</Button>
			{/snippet}
		</EmptyState>
	{:else}
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each current as x (x.e.id)}
				<li>
					<EnrollmentCard e={x.e} person={x.d.person} due={left(x)} charged={charged(x)} {many} />
				</li>
			{/each}
		</ul>
	{/if}
</PageSection>

{#if ended.length}
	<PageSection title={m.portal_enrollments_ended()} count={ended.length}>
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each ended as x (x.e.id)}
				<li>
					<EnrollmentCard e={x.e} person={x.d.person} due={left(x)} charged={charged(x)} {many} />
				</li>
			{/each}
		</ul>
	</PageSection>
{/if}
