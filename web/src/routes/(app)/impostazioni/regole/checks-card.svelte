<script lang="ts">
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import UsersIcon from '@lucide/svelte/icons/users';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';

	let { checks, reasons }: { checks: Schemas['Check'][]; reasons: Record<string, () => string> } =
		$props();

	const operations: Record<string, () => string> = {
		enrollment: m.op_enrollment,
		attendance: m.op_attendance,
		booking: m.op_booking,
		payment: m.op_payment,
		refund: m.op_refund,
		register: m.op_register,
		document: m.op_document
	};
	const example = '{"field": "person.age", "op": "lt", "value": {"param": "eta"}}';

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	let form = $state({
		code: '',
		name: '',
		condition: '',
		params: '{}',
		severity: 'warn',
		enforce_on: [] as string[],
		message: '',
		active: true
	});
	let error = $state<string | null>(null);
	let flagged = $state<{ name: string; people: Schemas['FlaggedPerson'][] } | null>(null);

	function edit(c?: Schemas['Check']) {
		editing = c?.id ?? null;
		codeTouched = !!c;
		form = {
			code: c?.code ?? '',
			name: c?.name ?? '',
			condition: JSON.stringify(c?.condition ?? { all: [] }, null, 2),
			params: JSON.stringify(c?.params ?? {}, null, 2),
			severity: c?.severity ?? 'warn',
			enforce_on: [...(c?.enforce_on ?? [])],
			message: c?.message ?? '',
			active: c?.active ?? true
		};
		open = true;
	}

	function toggle(op: string, on: boolean) {
		form.enforce_on = on ? [...form.enforce_on, op] : form.enforce_on.filter((o) => o !== op);
	}

	async function save() {
		let condition: unknown, params: unknown;
		try {
			condition = JSON.parse(form.condition);
			params = JSON.parse(form.params || '{}');
		} catch {
			throw new UserError(m.checks_json_invalid());
		}
		const body = { ...form, condition, params } as Schemas['CheckInput'];
		const res = await fetch(`/api/consistency-checks${editing ? `/${editing}` : ''}`, {
			method: editing ? 'PUT' : 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify(body)
		});
		if (res.status === 422) {
			const { error } = (await res.json()) as Schemas['CheckError'];
			throw new UserError(
				m.checks_condition_invalid({
					path: error.path || '—',
					reason: reasons[error.code]?.() ?? error.code
				})
			);
		}
		if (!res.ok) {
			const payload = await res.json().catch(() => null);
			throw new ApiError(res.status, payload?.error?.code ?? 'internal');
		}
	}

	async function people(c: Schemas['Check']) {
		error = null;
		try {
			const list = await api<Schemas['FlaggedPerson'][]>(`/consistency-checks/${c.id}/people`);
			flagged = { name: c.name, people: list };
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.checks_title()}</h2></Card.Title>
		<Card.Description>
			{checks.length === 0 ? m.checks_empty() : m.checks_description()}
		</Card.Description>
	</Card.Header>
	{#if checks.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each checks as c (c.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!c.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{c.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<Badge variant={severityVariant(c.severity)}>{severityLabel(c.severity)}</Badge>
								{#if !c.active}<Badge variant="outline">{m.checks_inactive()}</Badge>{/if}
								<span>
									{c.enforce_on.length
										? c.enforce_on.map((o) => operations[o]?.() ?? o).join(', ')
										: m.checks_enforce_none()}
								</span>
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.checks_people({ name: c.name })}
							onclick={() => people(c)}
						>
							<UsersIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.checks_edit({ name: c.name })}
							onclick={() => edit(c)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.checks_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.checks_new()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="check-name">{m.checks_name()}</Field.FieldLabel>
				<Input
					id="check-name"
					required
					bind:value={form.name}
					oninput={() => !codeTouched && (form.code = slug(form.name))}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="check-code">{m.checks_code()}</Field.FieldLabel>
				<Input
					id="check-code"
					class="font-mono"
					required
					bind:value={form.code}
					oninput={() => (codeTouched = true)}
				/>
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="check-condition">{m.checks_condition()}</Field.FieldLabel>
			<Textarea
				id="check-condition"
				rows={7}
				class="font-mono text-xs"
				spellcheck={false}
				bind:value={form.condition}
			/>
			<Field.FieldDescription>
				{m.checks_condition_hint()} <code class="text-xs">{example}</code>
			</Field.FieldDescription>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="check-params">{m.checks_params()}</Field.FieldLabel>
				<Textarea
					id="check-params"
					rows={3}
					class="font-mono text-xs"
					spellcheck={false}
					bind:value={form.params}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="check-severity">{m.checks_severity()}</Field.FieldLabel>
				<Choice
					id="check-severity"
					items={['info', 'warn', 'approval', 'block'].map((s) => ({
						value: s,
						label: severityLabel(s)
					}))}
					bind:value={form.severity}
				/>
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="check-message">{m.checks_message()}</Field.FieldLabel>
			<Input id="check-message" bind:value={form.message} />
			<Field.FieldDescription>{m.checks_message_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.checks_enforce_on()}</Field.FieldLegend>
			<div class="grid grid-cols-2 gap-3">
				{#each Object.entries(operations) as [op, label] (op)}
					<Field.Field orientation="horizontal">
						<Checkbox
							id="check-op-{op}"
							checked={form.enforce_on.includes(op)}
							onCheckedChange={(on) => toggle(op, on)}
						/>
						<Field.FieldLabel for="check-op-{op}" class="font-normal">{label()}</Field.FieldLabel>
					</Field.Field>
				{/each}
			</div>
		</Field.FieldSet>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="check-active">{m.checks_active()}</Field.FieldLabel>
			<Switch id="check-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<Dialog.Root open={flagged !== null} onOpenChange={(o) => !o && (flagged = null)}>
	<Dialog.Content>
		<Dialog.Header>
			<Dialog.Title>{flagged ? m.checks_people({ name: flagged.name }) : ''}</Dialog.Title>
		</Dialog.Header>
		{#if flagged?.people.length}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each flagged.people as p (p.id)}
					<li>
						<a
							class="block px-3 py-2 text-sm hover:bg-muted"
							href={resolve('/(app)/persone/[id]', { id: p.id })}
						>
							{p.last_name}
							{p.first_name}
						</a>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="text-sm text-muted-foreground">{m.checks_people_empty()}</p>
		{/if}
	</Dialog.Content>
</Dialog.Root>
