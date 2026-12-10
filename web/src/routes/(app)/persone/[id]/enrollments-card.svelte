<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { enrollmentStatus } from '../../offerte/status.js';

	/** Le iscrizioni della persona alle offerte, ognuna verso la sua offerta. */
	let { enrollments }: { enrollments: Schemas['PersonEnrollment'][] } = $props();
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const CLOSED = ['withdrawn', 'rejected', 'transferred'];
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.person_enrollments_title()}</h2></Card.Title>
	</Card.Header>
	<Card.Content>
		<ul class="flex flex-col divide-y text-sm">
			{#each enrollments as e (e.id)}
				<li
					class={[
						'flex flex-wrap items-center gap-2 py-1.5',
						CLOSED.includes(e.status) && 'opacity-60'
					]}
				>
					<span class="flex flex-1 flex-col">
						<a
							class="font-medium underline-offset-4 hover:underline"
							href={resolve('/(app)/offerte/[id]', { id: e.offer_id })}>{e.offer_name}</a
						>
						<span class="text-xs text-muted-foreground"
							>{date(e.created_at)}{e.participant_category
								? ` · ${e.participant_category}`
								: ''}</span
						>
					</span>
					<Badge variant={e.status === 'active' ? 'secondary' : 'outline'}>
						{enrollmentStatus[e.status]?.() ?? e.status}
					</Badge>
				</li>
			{/each}
		</ul>
	</Card.Content>
</Card.Root>
