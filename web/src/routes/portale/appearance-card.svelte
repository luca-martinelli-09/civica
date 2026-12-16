<script lang="ts">
	import { onMount } from 'svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { currentTheme, setTheme, type Theme } from '#lib/theme.js';

	/** Chiaro, scuro o come il sistema: la stessa scelta del menu del gestionale, su questo dispositivo. */
	let theme = $state<Theme>('sistema');
	onMount(() => {
		theme = currentTheme();
	});
	const themes: [Theme, () => string][] = [
		['chiaro', m.theme_light],
		['scuro', m.theme_dark],
		['sistema', m.theme_system]
	];
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2 id="aspetto">{m.theme()}</h2></Card.Title>
		<Card.Description>{m.theme_device_hint()}</Card.Description>
	</Card.Header>
	<Card.Content>
		<RadioGroup.Root
			value={theme}
			onValueChange={(t) => setTheme((theme = t as Theme))}
			aria-labelledby="aspetto"
			class="flex flex-wrap gap-x-6 gap-y-0"
		>
			{#each themes as [value, label] (value)}
				<label class="flex min-h-11 items-center gap-3 text-sm font-medium">
					<RadioGroup.Item {value} />
					{label()}
				</label>
			{/each}
		</RadioGroup.Root>
	</Card.Content>
</Card.Root>
