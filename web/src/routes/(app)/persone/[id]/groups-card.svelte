<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let { groups }: { groups: Schemas['GroupMember'][] } = $props();
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.person_groups_title()}</h2></Card.Title>
		{#if groups.length === 0}<Card.Description>{m.person_groups_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if groups.length > 0}
		<Card.Content>
			<ul class="flex flex-col gap-2 text-sm">
				{#each groups as g (g.id)}
					<li class="flex flex-col" class:opacity-60={g.valid_to}>
						<a
							class="font-medium hover:underline"
							href={resolve('/(app)/gruppi/[id]', { id: g.standing_group_id })}
						>
							{g.group_name}
						</a>
						<span class="text-xs text-muted-foreground">
							{g.position_label ?? g.position ?? ''}
							{m.groups_since({ date: date(g.valid_from) })}
							{#if g.valid_to}{m.groups_to({ date: date(g.valid_to) })}{/if}
						</span>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
</Card.Root>
