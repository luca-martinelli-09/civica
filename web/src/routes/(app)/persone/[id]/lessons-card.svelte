<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le lezioni della persona negli ultimi tre mesi, con la presenza registrata. */
	let { lessons }: { lessons: Schemas['FamilyLesson'][] } = $props();
	const when = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
	const present = $derived(lessons.filter((l) => l.attendance).length);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.person_lessons_title()}</h2></Card.Title>
		<Card.Description>
			{m.person_lessons_hint({ count: lessons.length, recorded: present })}
		</Card.Description>
	</Card.Header>
	<Card.Content>
		<ul class="flex flex-col divide-y text-sm">
			{#each lessons as l (l.id)}
				<li class="flex flex-wrap items-center gap-2 py-1.5">
					<span class="flex flex-1 flex-col">
						<a
							class="font-medium underline-offset-4 hover:underline"
							href={resolve('/(app)/registro/[id]', { id: l.id })}>{l.offer_name}</a
						>
						<span class="text-xs text-muted-foreground">{when(l.starts_at)}</span>
					</span>
					{#if l.attendance}
						<Badge variant="secondary">{l.attendance}</Badge>
					{:else}
						<Badge variant="outline">{l.state_label ?? m.home_to_record()}</Badge>
					{/if}
				</li>
			{/each}
		</ul>
	</Card.Content>
</Card.Root>
