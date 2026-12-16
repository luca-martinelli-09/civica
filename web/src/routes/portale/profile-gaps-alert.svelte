<script lang="ts">
	import UserPenIcon from '@lucide/svelte/icons/user-pen';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { signupFields } from '#lib/signup-labels.js';

	/** Chi nella famiglia ha dati da completare, con cosa manca e il collegamento per farlo. */
	let { gaps }: { gaps: Schemas['ProfileGaps'][] } = $props();

	const missing = (g: Schemas['ProfileGaps']) =>
		[
			...g.fields.map((f) => signupFields[f]().toLowerCase()),
			...g.custom,
			...g.consents.map((title) => m.portal_gaps_consent({ title }))
		].join(', ');
	// i consensi si danno nella pagina dei dati, il resto in quella di modifica
	const href = (g: Schemas['ProfileGaps']) =>
		g.fields.length || g.custom.length
			? `${resolve('/portale/dati/modifica')}?persona=${g.person_id}`
			: `${resolve('/portale/dati')}?persona=${g.person_id}#consensi`;
</script>

<Alert.Root role="status">
	<UserPenIcon aria-hidden="true" />
	<Alert.Title>{m.portal_gaps_title()}</Alert.Title>
	<Alert.Description>
		<ul class="flex flex-col gap-1">
			{#each gaps as g (g.person_id)}
				<li>
					<span class="font-medium text-foreground">{g.first_name}</span>: {missing(g)}.
					<!-- eslint-disable svelte/no-navigation-without-resolve -- da resolve(), più la persona -->
					<a
						href={href(g)}
						aria-label={m.portal_gaps_complete_of({ name: g.first_name })}
						class="rounded-sm font-medium text-primary underline-offset-4 outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring"
						>{m.portal_gaps_complete()}</a
					>
					<!-- eslint-enable svelte/no-navigation-without-resolve -->
				</li>
			{/each}
		</ul>
	</Alert.Description>
</Alert.Root>
