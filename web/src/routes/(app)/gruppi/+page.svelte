<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import GroupDialog from './group-dialog.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let open = $state(false);
	const unitName = (id: string) => data.units.find((u) => u.id === id)?.name ?? '';
</script>

<svelte:head><title>{m.groups_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.groups_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.groups_description()}</p>
	</div>
	<Button onclick={() => (open = true)} disabled={data.units.length === 0}>
		<PlusIcon data-icon="inline-start" />
		{m.groups_new()}
	</Button>
</header>

{#if data.groups.length === 0}
	<Empty.Root>
		<Empty.Header><Empty.Title>{m.groups_empty()}</Empty.Title></Empty.Header>
	</Empty.Root>
{:else}
	<div class="grid max-w-5xl gap-4 sm:grid-cols-2 lg:grid-cols-3">
		{#each data.groups as g (g.id)}
			<a href={resolve('/(app)/gruppi/[id]', { id: g.id })} class="rounded-xl focus-visible:ring-2">
				<Card.Root
					class={['h-full transition-colors hover:bg-muted/40', !g.active && 'opacity-60']}
				>
					<Card.Header>
						<Card.Title>{g.name}</Card.Title>
						<Card.Description>{unitName(g.section_id)}</Card.Description>
					</Card.Header>
					<Card.Content>
						<Badge variant="secondary">{m.groups_members_count({ count: g.members })}</Badge>
					</Card.Content>
				</Card.Root>
			</a>
		{/each}
	</div>
{/if}

<GroupDialog bind:open units={data.units} lists={data.lists} />
