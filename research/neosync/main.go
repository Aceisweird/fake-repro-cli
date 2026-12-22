// Optional benchmark adapter, separate from the local Python CLI.
// Transform a JSON array of CSV *data* rows with the archived Neosync library.
package main

import (
	"encoding/json"
	"log"
	"os"

	t "github.com/nucleuscloud/neosync/worker/pkg/benthos/transformers"
)

func main() {
	var rows [][]string
	if err := json.NewDecoder(os.Stdin).Decode(&rows); err != nil {
		log.Fatal(err)
	}
	keep, seed := true, int64(17)
	settings, err := t.NewTransformStringOpts(&keep, nil, nil, &seed)
	if err != nil {
		log.Fatal(err)
	}
	mask := t.NewTransformString()
	for _, row := range rows {
		for j, value := range row {
			masked, err := mask.Transform(value, settings)
			if err != nil {
				log.Fatal(err)
			}
			row[j] = *masked.(*string)
		}
	}
	if err := json.NewEncoder(os.Stdout).Encode(rows); err != nil {
		log.Fatal(err)
	}
}
