/** Gli elenchi preimpostati che l'esportazione personalizzata sa rifare: la stessa richiesta in
 * OData, da cui il costruttore riparte. Gli altri elenchi (prima nota, detrazioni, RASD…) usano
 * dati che il costruttore non ha. */
export const PRESETS: Record<string, string> = {
	people:
		'persons?$select=lastName,firstName,taxCode,birthDate,city,email,phone' +
		'&$filter=archived eq false&$orderby=lastName, firstName',
	members:
		'memberships?$select=number,person/lastName,person/firstName,person/taxCode,' +
		'person/birthDate,person/city,person/email,category,admittedOn,legalEntity/name' +
		'&$filter=active eq true&$orderby=number',
	members_book:
		'memberships?$select=number,person/lastName,person/firstName,person/taxCode,' +
		'person/birthDate,person/street,person/city,category,admittedOn,endedOn,endReason,' +
		'legalEntity/name&$orderby=number',
	enrolled:
		'enrollments?$select=person/lastName,person/firstName,person/taxCode,person/birthDate,' +
		"person/city,person/email,offer/name,status,enrolledOn&$filter=status eq 'active'" +
		'&$orderby=person/lastName, person/firstName',
	cards:
		'cards?$select=number,person/lastName,person/firstName,person/taxCode,' +
		'affiliationBody/name,season/code,validFrom,validTo,insurance' +
		'&$orderby=person/lastName, person/firstName'
};
