<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { kindName } from '#lib/notices.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		personId,
		consents,
		kinds
	}: { personId: string; consents: Schemas['PersonConsent'][]; kinds: Schemas['ConsentKind'][] } =
		$props();

	const statuses: Record<string, () => string> = {
		missing: m.consent_status_missing,
		granted: m.consent_status_granted,
		revoked: m.consent_status_revoked,
		pending_signature: m.consent_status_pending_signature,
		to_confirm: m.consent_status_to_confirm
	};
	const when = (iso: string) => new Date(iso).toLocaleString(getLocale());

	let open = $state(false);
	let current = $state<Schemas['PersonConsent'] | null>(null);
	let form = $state({ by: '', granted: 'true', declaration: false });
	const needsDeclaration = $derived(
		current?.guardian_signature_rule === 'one_with_declaration' &&
			current.guardians.length > 1 &&
			form.by !== '' &&
			form.granted === 'true'
	);

	function record(c: Schemas['PersonConsent']) {
		current = c;
		// chi decide da sé è proposto per primo; altrimenti il primo tutore che non ha firmato
		const missing = c.guardians.find((g) => !g.given) ?? c.guardians[0];
		form = {
			by: c.subject_decides || !missing ? '' : missing.id,
			granted: c.status === 'granted' ? 'false' : 'true',
			declaration: false
		};
		open = true;
	}

	const save = () =>
		api(`/persons/${personId}/consents`, {
			method: 'POST',
			body: {
				notice_id: current!.notice_id,
				granted: form.granted === 'true',
				given_by_person_id: form.by || null,
				declaration: needsDeclaration && form.declaration
			} satisfies Schemas['ConsentInput']
		});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.consents_title()}</h2></Card.Title>
		{#if consents.length === 0}<Card.Description>{m.consents_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if consents.length > 0}
		<Card.Content>
			<ul class="flex flex-col gap-4 text-sm">
				{#each consents as c (c.notice_id)}
					<li class="flex flex-col gap-1">
						<div class="flex flex-wrap items-center gap-2">
							<span class="flex-1 font-medium">
								{kindName(kinds, c.kind)}
								<span class="font-normal text-muted-foreground">
									· {m.notices_version({ version: c.version })}
								</span>
							</span>
							<Badge variant={c.status === 'granted' ? 'secondary' : 'outline'}>
								{statuses[c.status]?.() ?? c.status}
							</Badge>
							<Button size="sm" variant="outline" onclick={() => record(c)}>
								{m.consents_record()}
							</Button>
						</div>
						{#if c.older_version}
							<span class="text-xs text-muted-foreground">{m.consents_older_version()}</span>
						{/if}
						{#if !c.subject_decides && c.guardians.length > 0}
							<span class="text-xs text-muted-foreground">
								{c.guardians.map((g) => `${g.given ? '✓' : '–'} ${g.name}`).join(' · ')}
							</span>
						{/if}
						{#if c.history.length > 0}
							<details class="text-xs text-muted-foreground">
								<summary class="cursor-pointer"
									>{m.consents_history({ count: c.history.length })}</summary
								>
								<ul class="mt-1 flex flex-col gap-0.5">
									{#each c.history as a (a.id)}
										<li>
											{when(a.recorded_at)} · {a.granted
												? m.consents_given()
												: m.consents_revoked()}
											· {a.given_by_name ?? m.consents_subject()}
											· {m.notices_version({ version: a.version })}
											{#if a.declaration}· {m.consents_declaration_short()}{/if}
										</li>
									{/each}
								</ul>
							</details>
						{/if}
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
</Card.Root>

<FormDialog bind:open title={current?.title ?? ''} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="consent-by">{m.consents_by()}</Field.FieldLabel>
			<Choice
				id="consent-by"
				items={[
					{ value: '', label: m.consents_subject() },
					...(current?.guardians ?? []).map((g) => ({ value: g.id, label: g.name }))
				]}
				bind:value={form.by}
			/>
			{#if current && !current.subject_decides}
				<Field.FieldDescription>{m.consents_guardian_hint()}</Field.FieldDescription>
			{/if}
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="consent-granted">{m.consents_choice()}</Field.FieldLabel>
			<Choice
				id="consent-granted"
				items={[
					{ value: 'true', label: m.consents_give() },
					{ value: 'false', label: m.consents_revoke() }
				]}
				bind:value={form.granted}
			/>
		</Field.Field>
		{#if needsDeclaration}
			<Field.Field orientation="horizontal">
				<Checkbox id="consent-declaration" bind:checked={form.declaration} />
				<Field.FieldLabel for="consent-declaration" class="font-normal">
					{m.signatures_declaration()}
				</Field.FieldLabel>
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
