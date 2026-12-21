<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import IdCardIcon from '@lucide/svelte/icons/id-card';
	import UsersRoundIcon from '@lucide/svelte/icons/users-round';
	import { resolve } from '$app/paths';
	import Chip from '#lib/components/app/chip.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import FamilyActions from '../family-actions.svelte';
	import FamilyAvatar from '../family-avatar.svelte';
	import type { PageProps } from './$types';

	/**
	 * La famiglia: una riga per persona (apre la sua scheda: tessera, iscrizioni, registro,
	 * documenti), i suoi dati, e da qui si aggiunge un figlio o si invita l'altro genitore.
	 */
	let { data }: PageProps = $props();

	// le stesse iscrizioni «in corso» della panoramica
	const ENDED = ['withdrawn', 'transferred', 'rejected', 'completed'];
	const busy = (id: string) =>
		data.people
			.find((d) => d.person.id === id)
			?.enrollments.filter((e) => !ENDED.includes(e.status)).length ?? 0;
</script>

<svelte:head><title>{m.portal_nav_family()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_family()} description={m.portal_family_description()} />

<div class="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_20rem]">
	<section
		class="flex flex-col rounded-xl bg-card text-card-foreground ring-1 ring-foreground/10"
		aria-label={m.portal_nav_family()}
	>
		<ul class="flex flex-col divide-y">
			{#each data.family as p (p.id)}
				{@const n = busy(p.id)}
				<li class="flex flex-col">
					<a
						href={resolve('/portale/persona/[id]', { id: p.id })}
						class="flex min-h-18 items-center gap-4 px-5 py-4 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset md:px-6"
					>
						<FamilyAvatar person={p} family={data.family} size={48} />
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="truncate font-semibold">{p.first_name} {p.last_name}</span>
							<span class="text-sm text-muted-foreground">
								{p.relation === 'self' ? m.portal_self() : m.portal_ward()}
							</span>
						</span>
						<Chip tone={n ? 'success' : 'muted'} class="shrink-0">
							{n ? m.portal_activities_count({ count: n }) : m.portal_activities_none()}
						</Chip>
						<ChevronRightIcon class="shrink-0 text-muted-foreground" aria-hidden="true" />
					</a>
					<a
						href="{resolve('/portale/dati')}?persona={p.id}"
						class="-mt-3 flex min-h-11 items-center gap-2 self-start pr-5 pb-2 pl-[5.25rem] text-sm text-primary underline-offset-4 outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset md:pl-[5.75rem]"
					>
						<IdCardIcon class="size-4" aria-hidden="true" />
						{p.relation === 'self'
							? m.portal_data_title()
							: m.portal_data_of({ name: p.first_name })}
					</a>
				</li>
			{/each}
		</ul>
		<div class="border-t px-1 md:px-2"><FamilyActions family={data.family} /></div>
	</section>

	<aside class="flex flex-col gap-3 rounded-xl bg-card p-5 ring-1 ring-foreground/10">
		<span
			class="flex size-11 items-center justify-center rounded-lg bg-primary/10 text-primary"
			aria-hidden="true"><UsersRoundIcon class="size-5" /></span
		>
		<h2 class="type-section">{m.portal_family_manage()}</h2>
		<p class="text-sm text-muted-foreground">{m.portal_family_manage_hint()}</p>
	</aside>
</div>
