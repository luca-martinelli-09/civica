<script lang="ts">
	import { resolve } from '$app/paths';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import ConductCard from './conduct-card.svelte';
	import EngagementsCard from './engagements-card.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import FamilyActions from './family-actions.svelte';
	import LoansCard from './loans-card.svelte';
	import PreferencesCard from './preferences-card.svelte';
	import RequestsCard from './requests-card.svelte';
	import SafeguardingCard from './safeguarding-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.portal_title()} · {data.site.name}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl font-[650] tracking-[-0.02em]">
		{m.portal_hello({ name: data.me.first_name })}
	</h1>
	<p class="text-muted-foreground">{m.portal_description()}</p>
</header>

<Card.Root class="py-0">
	<ul class="flex flex-col divide-y">
		{#each data.family as p (p.id)}
			<li>
				<a
					href={resolve('/portale/persona/[id]', { id: p.id })}
					class="flex min-h-14 items-center gap-3 px-4 py-3 outline-none hover:bg-muted/50 focus-visible:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:ring-inset"
				>
					<PersonAvatar person={p} size={40} />
					<span class="flex-1">
						<span class="block font-medium">{p.first_name} {p.last_name}</span>
						<span class="text-sm text-muted-foreground">
							{p.relation === 'self' ? m.portal_self() : m.portal_ward()}
						</span>
					</span>
					<ChevronRightIcon class="text-muted-foreground" />
				</a>
			</li>
		{/each}
	</ul>
	<FamilyActions family={data.family} />
</Card.Root>

<ConductCard />

<LoansCard />

<RequestsCard />

{#each data.family.filter((f) => f.relation === 'self') as me (me.id)}
	<EngagementsCard person={me.id} />
{/each}

<SafeguardingCard />

<PreferencesCard />
