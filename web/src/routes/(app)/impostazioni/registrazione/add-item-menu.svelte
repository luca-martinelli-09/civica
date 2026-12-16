<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { kindName } from '#lib/notices.js';
	import { m } from '#lib/paraglide/messages.js';
	import { signupFields } from '#lib/signup-labels.js';

	/** «Aggiungi» in fondo a uno step: i dati, i campi e i consensi che la pagina non chiede ancora. */
	let {
		settings,
		used,
		onadd
	}: {
		settings: Schemas['FamilySignupSettings'];
		/** Le voci già nella pagina. */
		used: Schemas['SignupItem'][];
		onadd: (item: Schemas['SignupItem']) => void;
	} = $props();

	const fields = $derived(
		(Object.keys(signupFields) as Schemas['SignupField'][]).filter(
			(field) => !used.some((i) => i.type === 'field' && i.field === field)
		)
	);
	const custom = $derived(
		settings.custom_fields.filter((f) => !used.some((i) => i.type === 'custom' && i.key === f.key))
	);
	const groups = $derived([...new Set(custom.map((f) => f.group))]);
	const kinds = $derived(
		settings.consent_kinds.filter(
			(k) => !used.some((i) => i.type === 'consent' && i.kind === k.code)
		)
	);
</script>

<DropdownMenu.Root>
	<DropdownMenu.Trigger>
		{#snippet child({ props })}
			<Button {...props} variant="outline" size="sm" class="self-start">
				<PlusIcon data-icon="inline-start" />
				{m.family_signup_item_add()}
			</Button>
		{/snippet}
	</DropdownMenu.Trigger>
	<DropdownMenu.Content align="start" class="w-auto">
		<DropdownMenu.Sub>
			<DropdownMenu.SubTrigger disabled={!fields.length}>
				{m.family_signup_item_field()}
			</DropdownMenu.SubTrigger>
			<DropdownMenu.SubContent>
				{#each fields as field (field)}
					<DropdownMenu.Item onSelect={() => onadd({ type: 'field', field, required: false })}>
						{signupFields[field]()}
					</DropdownMenu.Item>
				{/each}
			</DropdownMenu.SubContent>
		</DropdownMenu.Sub>
		<DropdownMenu.Sub>
			<DropdownMenu.SubTrigger disabled={!custom.length}>
				{m.family_signup_item_custom()}
			</DropdownMenu.SubTrigger>
			<DropdownMenu.SubContent class="max-h-80 overflow-y-auto">
				{#each groups as group (group)}
					<DropdownMenu.Group>
						<DropdownMenu.GroupHeading>{group}</DropdownMenu.GroupHeading>
						{#each custom.filter((f) => f.group === group) as f (f.key)}
							<DropdownMenu.Item
								onSelect={() => onadd({ type: 'custom', key: f.key, required: f.required })}
							>
								{f.label}
							</DropdownMenu.Item>
						{/each}
					</DropdownMenu.Group>
				{/each}
			</DropdownMenu.SubContent>
		</DropdownMenu.Sub>
		<DropdownMenu.Sub>
			<DropdownMenu.SubTrigger disabled={!kinds.length}>
				{m.family_signup_item_consent()}
			</DropdownMenu.SubTrigger>
			<DropdownMenu.SubContent class="max-w-72">
				{#each kinds as k (k.code)}
					<DropdownMenu.Item
						onSelect={() => onadd({ type: 'consent', kind: k.code, required: k.required })}
					>
						<span class="flex flex-col">
							{kindName(settings.consent_kinds, k.code)}
							{#if !k.in_force}
								<span class="text-xs text-muted-foreground">{m.family_signup_no_notice()}</span>
							{/if}
						</span>
					</DropdownMenu.Item>
				{/each}
			</DropdownMenu.SubContent>
		</DropdownMenu.Sub>
		<DropdownMenu.Item onSelect={() => onadd({ type: 'text', title: null, body: '' })}>
			{m.family_signup_item_text()}
		</DropdownMenu.Item>
	</DropdownMenu.Content>
</DropdownMenu.Root>
